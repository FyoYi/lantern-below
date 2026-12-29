pub mod atlas;
pub mod valley;
use crate::arena::{
    HEIGHT, Map, MapView, Obstacle, TARGET_CONSOLE_POS, TRAINING_BENCH_Y, TRAINING_LINE_Y, WIDTH,
};
use crate::armor::{ArmorLevel, ArmorState};
use crate::balance::combat_balance;
use crate::carbine::{CarbineEffects, FLASH_TIME, LoosePart, SMOKE_TIME, TRACE_TIME};
use crate::editor::ai::{TEAM_MSG_HUD_TTL, TeamSignal};
use crate::editor::combat::{Battle, DropItem, KillCause, PlayMode, ShopItem, SpawnChoice};
use crate::game::{
    Bolt, DAMAGE_POPUP_TIME, DamagePopup, ENEMY_BOLT_HEIGHT, ENEMY_SPAWN_TIME, Enemy, EnemyKind,
    Game, HitMarker, KillBanner, KillVictim, Phase, SparkKind, ThrowLocation, thrown_tip,
};
use crate::gear_art::GearSprites;
use crate::grenade::{GrenadeKind, GrenadeWorld, SlotEntry, SlotItem};
use crate::hero::HeroArt;
use crate::localization::Language;
use crate::menu::{
    config::{BindAction, KeyBindings},
    widgets::{
        ACCENT_GOLD, ACCENT_GOLD_HI, BG_SCRIM, BORDER_ACTIVE, BORDER_SUBTLE, SEMANTIC_DANGER,
        SEMANTIC_OK, SEMANTIC_OXYGEN, SURFACE_0, SURFACE_1, SURFACE_2, SURFACE_HOVER,
        TEXT_DISABLED, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, ToastTone, draw_flat_panel,
        draw_flat_toast, draw_hairline_rect, draw_hgrad_rect, hud_overlay_state, mark_tip_seen,
        platform_accent, seen_tips_mask, with_alpha,
    },
};
use crate::pixel_text::{label, label_shadow, width};
use crate::training::{
    LANE_EDGES, Pickup, TARGET_DISTANCES, TargetSettings, TrainingRange, TrainingTarget,
    WEAPON_RESET_TIME, WeaponBench,
};
use crate::weapon::{GRIP_HEIGHT, HEALTH_UNITS_PER_POINT, HeldPose, WeaponKind};
use crate::weapon_art::WeaponSprites;
use crate::weapon_settings::{MeleeField, WeaponProfiles};
use macroquad::prelude::*;

const INK: Color = color_u8!(11, 15, 24, 255);
const PANEL: Color = color_u8!(21, 29, 42, 255);
const EDGE: Color = color_u8!(45, 60, 73, 255);
const MUTED: Color = color_u8!(142, 165, 176, 255);
const IVORY: Color = color_u8!(237, 233, 215, 255);
const GOLD: Color = color_u8!(255, 201, 124, 255);
const AQUA: Color = color_u8!(117, 224, 205, 255);
const CORAL: Color = color_u8!(251, 119, 122, 255);
const VIOLET: Color = color_u8!(164, 137, 227, 255);
const AIM_RING: Vec2 = Vec2::new(14.0, 9.0);
const FOG_UNEXPLORED: Color = color_u8!(5, 8, 13, 255);

#[derive(Default, Clone, Copy)]
pub struct PingWheelUi {
    pub holding: bool,
    pub open: bool,
    pub hold_time: f32,
    pub origin_screen: Vec2,
    pub origin_world: Vec2,
    pub hovered_sector: Option<usize>,
    pub last_click_time: f32,
}

pub const PING_WHEEL_SECTORS: [TeamSignal; 6] = [
    TeamSignal::EnemySpotted,
    TeamSignal::FocusTarget,
    TeamSignal::AssignFlank,
    TeamSignal::NeedBackup,
    TeamSignal::AssignSuppress,
    TeamSignal::LootDrop,
];

fn town_name(
    s: crate::editor::delta::Survey,
    index: usize,
    name: &'static str,
    lang: Language,
) -> &'static str {
    use crate::editor::delta::Survey::*;
    let names = match s {
        Frost => FROST_NAMES,
        Archipelago => ISLAND_NAMES,
        Delta => [
            "Pine", "Mill", "Port", "Clay", "Fields", "Beacon", "Salt", "Quarry", "Reeds", "South",
        ],
    };
    lang.text(names[index], name)
}

const ISLAND_NAMES: [&str; 10] = [
    "Tide Light",
    "Driftwood",
    "Palm Lagoon",
    "N. Docks",
    "Wreck Reef",
    "Coral Atoll",
    "South Fort",
    "Fisher Bay",
    "Salt Twins",
    "Reef Light",
];
const FROST_NAMES:[&str;10]=["Pine Mill","Aurora","North Mine","Birch Post","Windport","Slope Camp","Sled Stop","Rime Town","Ice Bay","Brook"];
fn survey_title(b: &Battle, lang: Language) -> &'static str {
    if b.board.survey()==Some(crate::editor::delta::Survey::Frost){lang.text("Frost Lake","霜镜雪原")}else if b.board.survey() == Some(crate::editor::delta::Survey::Archipelago) {
        lang.text("Azure Archipelago", "苍溟群岛")
    } else {
        lang.text("Mist Valley", "雾汀河谷")
    }
}

pub struct MinimapCache {
    overhead: Option<airlift::Overhead>,
    survey: Option<crate::editor::delta::Survey>,
    side: usize,
    image: Image,
    texture: Texture2D,
    last_refresh: f32,
    last_ignore_fog: bool,
    last_board_ver: u32,
    last_time: f32,
}

impl MinimapCache {
    pub fn new() -> Self {
        let image = Image::gen_image_color(1, 1, Color::new(0.0, 0.0, 0.0, 0.0));
        let texture = Texture2D::from_image(&image);
        texture.set_filter(FilterMode::Nearest);
        Self {
            side: 0,
            image,
            texture,
            overhead:None,
            survey: None,
            last_refresh: -10.0,
            last_ignore_fog: false,
            last_board_ver: u32::MAX,
            last_time: -1.0,
        }
    }

    fn draw_terrain(
        &mut self,
        game: &Game,
        b: &Battle,
        origin: Vec2,
        extent: f32,
        ignore_fog: bool,
        show_labels: bool,
        lang: Language,
    ) {
        let side = b.board.side().max(1);
        let board_ver = b.board_version;
        let match_restarted = game.time < self.last_time;
        self.last_time = game.time;
        let dirty = self.survey != b.board.survey() || self.side != side
            || self.last_ignore_fog != ignore_fog
            || self.last_board_ver != board_ver
            || match_restarted
            || (game.time - self.last_refresh).abs() >= 0.12;
        if dirty {
            if self.side != side {
                self.image = Image::gen_image_color(
                    side as u16,
                    side as u16,
                    color_u8!(31, 48, 54, 255),
                );
                self.texture = Texture2D::from_image(&self.image);
                self.texture.set_filter(FilterMode::Nearest);
                self.side = side;
            }
            let active_fog = if ignore_fog || game.dev_overlay.disable_player_fog || matches!(game.phase, Phase::Won | Phase::Lost) {
                None
            } else {
                game.fog.as_ref()
            };
            use crate::editor::board::CellKind;
            use crate::editor::fog::Visibility;
            for y in 0..side as i32 {
                for x in 0..side as i32 {
                    let tile = ivec2(x, y);
                    let kind = b.board.cell_kind(tile);
                    let color = if let Some(fog) = active_fog {
                        match fog.tile_state(tile) {
                            Visibility::Unexplored => match kind {
                                CellKind::Floor => color_u8!(13, 20, 25, 255),
                                CellKind::Void => color_u8!(6, 9, 14, 255),
                                CellKind::WoodLow | CellKind::WoodHigh => {
                                    color_u8!(44, 34, 26, 255)
                                }
                                CellKind::StoneLow
                                | CellKind::StoneHigh
                                | CellKind::Boundary => color_u8!(30, 38, 44, 255),
                            },
                            Visibility::Explored => match kind {
                                CellKind::Floor => color_u8!(17, 27, 32, 255),
                                CellKind::Void => color_u8!(7, 10, 15, 255),
                                CellKind::WoodLow | CellKind::WoodHigh => {
                                    color_u8!(68, 49, 34, 255)
                                }
                                CellKind::StoneLow
                                | CellKind::StoneHigh
                                | CellKind::Boundary => color_u8!(44, 54, 59, 255),
                            },
                            Visibility::Visible => match kind {
                                CellKind::Floor => color_u8!(31, 48, 54, 255),
                                CellKind::Void => color_u8!(9, 13, 19, 255),
                                CellKind::WoodLow | CellKind::WoodHigh => {
                                    color_u8!(140, 96, 58, 255)
                                }
                                CellKind::StoneLow => color_u8!(114, 130, 134, 255),
                                CellKind::StoneHigh | CellKind::Boundary => {
                                    color_u8!(92, 108, 114, 255)
                                }
                            },
                        }
                    } else {
                        match kind {
                            CellKind::Floor => color_u8!(31, 48, 54, 255),
                            CellKind::Void => color_u8!(9, 13, 19, 255),
                            CellKind::WoodLow | CellKind::WoodHigh => {
                                color_u8!(128, 86, 52, 255)
                            }
                            _ => color_u8!(77, 91, 96, 255),
                        }
                    };
                    let color =
                        if b.board.material_is(ivec2(x, y), b'd') && kind.is_solid()
                        {
                            CORAL
                        } else if b.board.broken_pane(ivec2(x, y)) {
                            color_u8!(120, 94, 78, 255)
                        } else if matches!(side, 193 | 255 | 384) {
                            valley::swatch(&b.board, x, y)
                        } else {
                            color
                        };
                    self.image.set_pixel(x as u32, y as u32, color);
                }
            }
            self.texture.update(&self.image);
            self.last_refresh = game.time;
            self.last_ignore_fog = ignore_fog;
            self.last_board_ver = board_ver;
            self.survey=b.board.survey();
        }
        draw_texture_ex(
            &self.texture,
            origin.x,
            origin.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(extent, extent)),
                ..Default::default()
            },
        );
        if let Some(survey)=b.board.survey() {
            let unit=extent/side as f32;
            if survey==crate::editor::delta::Survey::Archipelago{fleet::chart_overlay(b,origin,unit,show_labels && extent>=140.);}
            if survey==crate::editor::delta::Survey::Delta {for y in crate::editor::delta::CROSS{
                let (x,w)=crate::editor::delta::channel(y);
                let (x,w,y)=(x*3/2+1,w*3/2,y*3/2+1);
                let col=if survey.art(x,y)==b'~'{SEMANTIC_OXYGEN}else{ACCENT_GOLD};
                draw_rectangle(origin.x+(x-w-1)as f32*unit,origin.y+y as f32*unit,(w*2+3)as f32*unit,1.5,col);
            }}

            if show_labels {
                for (index, (x, y, name)) in survey.towns().into_iter().enumerate() {
                    let text = town_name(survey,index,name,lang);
                    let at = origin + vec2(x as f32, y as f32) * unit;
                    if extent >= 140. {
                        let tw = width(text, 0.42);
                        let th = crate::pixel_text::height(text, 0.42);
                        let pill = Rect::new(
                            (at.x - tw * 0.5 - 2.5).round(),
                            (at.y - th * 0.5 - 1.5).round(),
                            (tw + 5.0).round(),
                            (th + 3.0).round(),
                        );
                        draw_rectangle(pill.x, pill.y, pill.w, pill.h, color_u8!(13, 17, 23, 178));
                        label(
                            text,
                            (at.x - tw * 0.5).round(),
                            (at.y - th * 0.5).round(),
                            0.42,
                            TEXT_PRIMARY,
                        );
                    } else {
                        draw_rectangle(at.x - 1., at.y - 1., 2., 2., TEXT_PRIMARY);
                    }
                }
            }
        }
    }
}

pub fn ping_wheel_center(origin: Vec2) -> Vec2 {
    vec2(
        origin.x.clamp(54.0, WIDTH - 54.0),
        origin.y.clamp(54.0, HEIGHT - 54.0),
    )
}

pub fn ping_wheel_sector_from_delta(delta: Vec2) -> Option<usize> {
    if delta.length() < 11.0 {
        return None;
    }
    let deg = delta.y.atan2(delta.x).to_degrees();
    let shifted = (deg + 90.0 + 30.0).rem_euclid(360.0);
    Some(((shifted / 60.0).floor() as usize).min(5))
}

fn disambiguate_name<F>(count: usize, slot_idx: usize, lang: Language, mut role_at: F) -> String
where
    F: FnMut(usize) -> Option<crate::editor::combat::Role>,
{
    let Some(role) = role_at(slot_idx) else {
        return crate::editor::IDS[slot_idx].to_owned();
    };
    if role == crate::editor::combat::Role::Empty {
        return crate::editor::IDS[slot_idx].to_owned();
    }
    let base = crate::editor::role_name(role, lang);
    let mut total = 0usize;
    let mut ord = 0usize;
    for j in 0..count {
        let Some(other) = role_at(j) else {
            continue;
        };
        if other == crate::editor::combat::Role::Empty {
            continue;
        }
        if crate::editor::role_name(other, lang).eq_ignore_ascii_case(base) {
            total += 1;
            if j <= slot_idx {
                ord += 1;
            }
        }
    }
    if total <= 1 {
        base.to_owned()
    } else {
        format!("{base}#{ord}")
    }
}

fn slot_display_name(
    slots: &[crate::editor::combat::Slot],
    slot_idx: usize,
    lang: Language,
) -> String {
    disambiguate_name(slots.len(), slot_idx, lang, |j| {
        slots.get(j).map(|s| s.role)
    })
}

fn fighter_display_name(
    b: &crate::editor::combat::Battle,
    slot_idx: usize,
    lang: Language,
) -> String {
    if let Some(d) = &b.facility
        && slot_idx > 0
    {
        if d.room == 2 {
            return lang.text("Lurker", "潜伏者").into();
        }
        if d.room == 4 {
            return String::new();
        }
        if d.room == 1 && (8..=11).contains(&slot_idx) {
            return match lang {
                Language::English => ["No Vest", "Lv.1", "Lv.2", "Lv.3"][slot_idx - 8],
                Language::SimplifiedChinese => ["无甲", "1级甲", "2级甲", "3级甲"][slot_idx - 8],
            }
            .into();
        }
        return match slot_idx {
            1 => lang.text("Dummy", "测伤人偶").into(),
            2 => lang.text("Static", "固定靶").into(),
            3 => lang.text("Moving", "移动靶").into(),
            4..=7 => format!("{} {}", lang.text("Patrol", "巡逻"), slot_idx - 3),
            _ => format!("{} {}", lang.text("Line", "阵列"), slot_idx - 7),
        };
    }
    if b.rules.battle().guards && slot_idx >= crate::editor::combat::guards::FIRST {
        return format!(
            "{} {:02}",
            lang.text("Guard", "卫兵"),
            slot_idx - crate::editor::combat::guards::FIRST + 1
        );
    }
    if let Some(name) = b.slot_name(slot_idx) {
        return name.to_owned();
    }
    disambiguate_name(b.fighters.len(), slot_idx, lang, |j| {
        b.fighters.get(j).and_then(|f| f.as_ref()).map(|f| f.slot.role)
    })
}

fn fighter_accent(b: &Battle, slot: usize) -> Color {
    if b.rules.play_mode == PlayMode::ControlPoint || b.has_multi_member_teams() {
        crate::editor::team_color(b.team_of(slot))
    } else {
        crate::editor::ACCENTS[slot]
    }
}

fn draw_control_zones(b: &Battle, time: f32) {
    for z in &b.zones {
        let color = match z.owner {
            Some(t) if !z.contested => crate::editor::team_color(t),
            _ if z.contested => GOLD,
            _ => MUTED,
        };
        let pulse = 0.20 + 0.08 * (time * 3.5 + z.id as f32).sin();
        draw_circle(
            z.pos.x,
            z.pos.y,
            z.radius,
            Color { a: pulse, ..color },
        );
        draw_circle_lines(
            z.pos.x,
            z.pos.y,
            z.radius,
            2.0,
            Color { a: 0.85, ..color },
        );
        let frac = (z.remaining / z.max_duration.max(1.0)).clamp(0.0, 1.0);
        let label_str = format!("{:.0}s", z.remaining.ceil());
        let w = width(&label_str, 0.72);
        outlined_label(
            &label_str,
            (z.pos.x - w * 0.5).round(),
            z.pos.y - 11.0,
            0.72,
            color,
        );
        let bar_w = 24.0;
        rect(z.pos.x - bar_w * 0.5, z.pos.y - 2.0, bar_w, 2.0, INK);
        rect(
            z.pos.x - bar_w * 0.5,
            z.pos.y - 2.0,
            bar_w * frac,
            2.0,
            color,
        );
        let cnt_str = format!("{}:{}", z.team_counts[0], z.team_counts[1]);
        let cw = width(&cnt_str, 0.65);
        outlined_label(
            &cnt_str,
            (z.pos.x - cw * 0.5).round(),
            z.pos.y + 3.0,
            0.65,
            IVORY,
        );
    }
}

pub struct FogRenderer {
    touchdown: Option<(touchdown::Approach, Texture2D)>,
    image: Image,
    texture: Texture2D,
    scene_image: Image,
    scene_texture: Texture2D,
    scene_size: (u16, u16),
}

impl FogRenderer {
    pub fn new() -> Self {
        let grid = crate::editor::fog::GRID as u16;
        let image = Image::gen_image_color(grid, grid, FOG_UNEXPLORED);
        let texture = Texture2D::from_image(&image);
        texture.set_filter(FilterMode::Nearest);

        let scene_w = 120u16;
        let scene_h = 68u16;
        let scene_image = Image::gen_image_color(scene_w, scene_h, FOG_UNEXPLORED);
        let scene_texture = Texture2D::from_image(&scene_image);
        scene_texture.set_filter(FilterMode::Nearest);
        Self {
            touchdown: None,
            image,
            texture,
            scene_image,
            scene_texture,
            scene_size: (scene_w, scene_h),
        }
    }

    pub fn draw(&mut self, fog: &crate::editor::fog::FogOfWar) {
        use crate::editor::fog::Visibility;
        let n=fog.grid() as u16;
        if self.image.width!=n {
            self.image=Image::gen_image_color(n,n,FOG_UNEXPLORED);
            self.texture=Texture2D::from_image(&self.image);
            self.texture.set_filter(FilterMode::Nearest);
        }
        let (pixels, _) = self.image.bytes.as_chunks_mut::<4>();
        for (cell, pixel) in pixels.iter_mut().enumerate() {
            *pixel = match fog.cell_state(cell) {
                Visibility::Unexplored => [5, 8, 13, 255],
                Visibility::Explored => [7, 11, 18, 150],
                Visibility::Visible => [5, 8, 13, 0],
            };
        }
        self.texture.update(&self.image);
        draw_texture_ex(
            &self.texture,
            0.0,
            0.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(Vec2::splat(fog.world_size())),
                ..Default::default()
            },
        );
    }

    pub fn draw_scene(&mut self, vision: &crate::editor::fog::SceneVision) {
        let (w, h) = vision.size();
        let target_size = (w as u16, h as u16);
        if self.scene_size != target_size {
            self.scene_image = Image::gen_image_color(target_size.0, target_size.1, FOG_UNEXPLORED);
            self.scene_texture = Texture2D::from_image(&self.scene_image);
            self.scene_texture.set_filter(FilterMode::Nearest);
            self.scene_size = target_size;
        }
        let (pixels, _) = self.scene_image.bytes.as_chunks_mut::<4>();
        for (cell, pixel) in pixels.iter_mut().enumerate() {
            *pixel = if vision.is_cell_visible(cell) {
                [5, 8, 13, 0]
            } else {
                [7, 11, 18, 145]
            };
        }
        self.scene_texture.update(&self.scene_image);
        let bounds = vision.bounds();
        draw_texture_ex(
            &self.scene_texture,
            bounds.x,
            bounds.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(bounds.size()),
                ..Default::default()
            },
        );
    }
}

#[derive(Clone, Copy)]
enum WorldVision<'a> {
    Skirmish(&'a crate::editor::fog::FogOfWar),
    Scene(&'a crate::editor::fog::SceneVision),
}

impl WorldVision<'_> {
    fn is_world_visible(self, pos: Vec2) -> bool {
        match self {
            Self::Skirmish(fog) => fog.is_world_visible(pos),
            Self::Scene(vision) => vision.is_world_visible(pos),
        }
    }

    fn can_see_wall_only(self, game: &Game, pos: Vec2) -> bool {
        match self {
            Self::Skirmish(fog) => match game.live_map() {
                Map::Skirmish(setup) => fog.can_see_wall_only(&setup.board, pos),
                _ => true,
            },
            Self::Scene(vision) => vision.can_see_wall_only(game.map.obstacles(), pos),
        }
    }
}

pub mod facility;
mod fleet;
mod airlift;
mod touchdown;
pub fn draw_world(
    game: &Game,
    hero: &HeroArt,
    weapons: &WeaponSprites,
    gear: &GearSprites,
    visible: Rect,
    language: Language,
    fog_renderer: &mut FogRenderer,
    free_cam: bool,
) {
    let active_fog = if free_cam
        || game.drill().is_some_and(|d| !d.fog_on())
        || game.dev_overlay.disable_player_fog
        || matches!(game.phase, Phase::Won | Phase::Lost)
    {
        None
    } else {
        game.fog.as_ref()
    };
    let active_scene = if game.dev_overlay.disable_player_fog
        || matches!(game.phase, Phase::Won | Phase::Lost)
    {
        None
    } else {
        game.scene_vision.as_ref()
    };
    let vision_mask = active_fog
        .map(WorldVision::Skirmish)
        .or_else(|| active_scene.map(WorldVision::Scene));
    clear_background(if active_fog.is_some_and(|fog| fog.fog_enabled()) {
        FOG_UNEXPLORED
    } else {
        INK
    });
    if let Map::Skirmish(setup) = game.map {
        let board = game.battle.as_ref().map_or(&setup.board, |b| &b.board);
        if let Some(d) = game.drill() {
            facility::floor(game, d, visible, language);
        } else {
            match_floor(
                visible,
                board,
                &setup,
                active_fog,
                language,
                game.battle.as_deref(),
            );
        }
        if let Some(b) = &game.battle {
            survival::circles(b, None);
            if b.board.survey()==Some(crate::editor::delta::Survey::Frost){
                valley::ski_cables();
            }
            if let Some(r)=b.survival.as_ref().filter(|r|!r.boats.is_empty()){
                fleet::ports(visible);
                let eye = if free_cam { None } else if game.has_live_player() {
                    Some(game.player.pos)
                } else { b.observed().map(|(_,f)|f.pos) };
                for boat in &r.boats {
                    if visible.overlaps(&Rect::new(boat.pos().x-370.,boat.pos().y-370.,740.,740.))
                        && (boat.line.is_some() || vision_mask.is_none_or(|v|v.is_world_visible(boat.pos()))) {
                        fleet::ship(boat,game.time,eye);
                    }
                }
            }
            if !b.zones.is_empty() {
                draw_control_zones(b, game.time);
            }
            if !free_cam && !b.team_chat_log.is_empty() {
                let viewer_team = if game.has_live_player() {
                    setup.human().map(|s| b.team_of(s))
                } else {
                    b.observed().map(|(i, _)| b.team_of(i))
                };
                if let Some(vt) = viewer_team {
                    for m in &b.team_chat_log {
                        if m.team == vt
                            && b.time - m.time <= TEAM_MSG_HUD_TTL
                            && let Some(pos) = m.packet.pos
                        {
                            let age = b.time - m.time;
                            let alpha = (1.0 - age / TEAM_MSG_HUD_TTL).clamp(0.0, 1.0);
                            let col = ping_signal_color(m.packet.signal, crate::editor::team_color(vt));
                            let pulse = 5.0 + (game.time * 7.0).sin() * 2.0;
                            draw_circle_lines(
                                pos.x,
                                pos.y,
                                pulse,
                                1.2,
                                Color {
                                    a: alpha * 0.55,
                                    ..col
                                },
                            );
                        }
                    }
                }
            }
        }
    } else if let Some(range) = &game.training {
        training_chamber(range, gear, visible, language);
        for armor in &range.dropped_armor {
            if visible.contains(armor.pos) {
                shadow(armor.pos, 8.0);
                gear.draw_armor(armor.armor.level, armor.pos - Vec2::Y * 2.0, vec2(12.0, 12.0), WHITE);
            }
        }
        for pack in &range.dropped_backpacks {
            if visible.contains(pack.pos) {
                shadow(pack.pos, 8.0);
                gear.draw_backpack(
                    pack.kind,
                    pack.pos - Vec2::Y * 2.0,
                    vec2(12.0, 12.0),
                    WHITE,
                );
            }
        }
        for ammo in &range.dropped_ammo {
            if visible.contains(ammo.pos) {
                shadow(ammo.pos, 7.0);
                gear.draw_ammo(
                    ammo.caliber,
                    ammo.pos - Vec2::Y * 2.0,
                    vec2(11.0, 11.0),
                    WHITE,
                );
            }
        }
        for att in &range.dropped_attachments {
            if visible.contains(att.pos) {
                shadow(att.pos, 7.0);
                gear.draw_attachment(
                    att.kind,
                    att.pos - Vec2::Y * 2.0,
                    vec2(11.0, 11.0),
                    WHITE,
                );
            }
        }
        for item in &range.dropped {
            if visible.contains(item.pos) {
                shadow(item.pos, 10.0);
                draw_slot_entry_drop(weapons, item.entry, item.pos, item.direction, game.time);
            }
        }
    } else {
        chamber(game.time);
    }
    let active_grenades = game.active_grenades();
    if let Some(b) = &game.battle {
        for &t in &b.scorched {
            let p = crate::editor::board::center(t);
            if visible.contains(p) && vision_mask.is_none_or(|v| v.is_world_visible(p)) {
                if b.board.cover(t) {
                    draw_rectangle(p.x - 16., p.y - 16., 32., 32., color_u8!(59, 49, 35, 255));
                }
                draw_ellipse(p.x, p.y, 16., 14., 0., color_u8!(29, 20, 16, 174));
            }
        }
    }
    draw_fire_zones(active_grenades, vision_mask, game.time);
    if let Some(b)=&game.battle && let Map::Skirmish(setup)=game.map {
        let render=|beam:crate::laser::Beam|beam.visible(|p|vision_mask.is_none_or(|v|v.is_world_visible(p)),crate::laser::draw);
        for (i,slot) in b.fighters.iter().enumerate(){
            if slot.is_none(){continue;}
            let local=(Some(i)==setup.human()).then_some(&game.player);
            if let Some(beam)=b.laser(i,local){render(beam);}
        }
        for &beam in &b.visible_lasers {
            render(beam);
        }
    }
    for casing in &game.carbine_effects.casings {
        if vision_mask.is_some_and(|vision| !vision.is_world_visible(casing.ground)) {
            continue;
        }
        if casing.height == 0.0 {
            draw_casing(casing);
        } else {
            loose_part_shadow(casing, 3.0);
        }
    }
    for magazine in &game.carbine_effects.magazines {
        if vision_mask.is_some_and(|vision| !vision.is_world_visible(magazine.ground)) {
            continue;
        }
        if magazine.height == 0.0 {
            draw_dropped_magazine(weapons, magazine);
        } else {
            loose_part_shadow(magazine, 5.0);
        }
    }

    let throw_locations = || {
        [&game.spear_location, &game.dagger_location]
            .into_iter()
            .chain(&game.training_throws)
    };
    for spear in throw_locations().filter_map(|location| match location {
        ThrowLocation::Dropped(spear) => Some(spear),
        _ => None,
    }) {
        if vision_mask.is_some_and(|vision| !vision.is_world_visible(spear.grip)) {
            continue;
        }
        shadow(spear.grip, 7.0);
        let grip = spear.grip - Vec2::Y * spear.height;
        let pose = HeldPose {
            offset: Vec2::ZERO,
            direction: spear.direction,
        };
        weapons.draw(spear.kind, grip, pose, spear.direction.x < 0.0, WHITE);
    }

    let player = &game.player;
    let active = game.has_live_player();
    let watched = (!active)
        .then(|| game.battle.as_ref().and_then(|b| b.observed()).map(|(i, _)| i))
        .flatten();
    let ring_color = if player.spear.charge_fraction().is_some() {
        GOLD
    } else if let Some(b) = &game.battle
        && let Map::Skirmish(s) = game.map
        && let Some(i) = s.human()
    {
        fighter_accent(b, i)
    } else if let Map::Skirmish(s) = game.map {
        s.human()
            .map_or(with_alpha(TEXT_PRIMARY, 0.88), |i| crate::editor::ACCENTS[i])
    } else {
        with_alpha(TEXT_PRIMARY, 0.88)
    };
    let feet = player.pos.round();
    let in_water_grounded = game.battle.as_ref().is_some_and(|b| {
        (!b.aboard(player.pos) && b.board.deep(player.pos) && player.height <= 0.25)
            || (!b.aboard(player.pos) && b.board.shallow(player.pos) && player.height < 4.25)
    });
    if active && vision_mask.is_none() && !in_water_grounded && !game.battle.as_ref().is_some_and(|b|b.aboard(player.pos)) {
        shadow(player.pos, 12.0 - player.height * 0.1);
        draw_ellipse_lines(feet.x, feet.y, AIM_RING.x, AIM_RING.y, 0.0, 3.0, INK);
        draw_ellipse_lines(feet.x, feet.y, AIM_RING.x, AIM_RING.y, 0.0, 1.0, ring_color);
    }

    enum Actor<'a> {
        Player,
        Enemy(&'a Enemy),
        Rival(usize, &'a crate::editor::combat::Fighter, bool),
        Crate(&'a crate::editor::combat::SupplyCrate),
        Drop(&'a crate::editor::combat::GroundDrop),
        Barricade(IVec2, crate::editor::board::CellKind, u16, u64),
        Obstacle(Obstacle),
        Target(&'a TrainingTarget, TargetSettings),
        WeaponTable(&'a TrainingRange),
        TargetConsole,
    }
    let obstacles = game.map.obstacles();
    for enemy in &game.enemies {
        if enemy.age >= ENEMY_SPAWN_TIME
            && active_scene.is_none_or(|vision| vision.can_see_point(obstacles, enemy.pos))
        {
            shadow(enemy.pos, 9.0);
        }
    }
    let mut actors = Vec::with_capacity(game.enemies.len() + obstacles.len() + 2);
    if active && vision_mask.is_none() {
        actors.push((player.pos.y, Actor::Player));
    }
    if let Map::Skirmish(setup) = game.map {
        use crate::editor::board::*;
        let board = game.battle.as_ref().map_or(&setup.board, |b| &b.board);
        let first = cell(visible.point() - TILE).max(IVec2::ZERO);
        let last = cell(vec2(visible.right(), visible.bottom()) + TILE)
            .min(IVec2::splat(board.side() as i32 - 1));
        for y in first.y..=last.y {
            for x in first.x..=last.x {
                let tile = ivec2(x, y);
                let kind = board.cell_kind(tile);
                if kind.is_obstacle()
                    && !active_fog.is_some_and(|fog| {
                        fog.tile_state(tile) == crate::editor::fog::Visibility::Unexplored
                    })
                {
                    let hp = game
                        .battle
                        .as_ref()
                        .map_or_else(|| board.obstacle_max_hp(tile), |b| b.obstacle_hp(tile));
                    let sort_y = if board.is_tree(tile) {
                        y as f32 * TILE + 29.0
                    } else {
                        (y + 1) as f32 * TILE
                    };
                    actors.push((
                        sort_y,
                        Actor::Barricade(tile, kind, hp, setup.seed),
                    ));
                }
            }
        }
        if let Some(b) = &game.battle {
            for cr in &b.crates {
                if vision_mask.is_none_or(|v| v.is_world_visible(cr.pos)) {
                    actors.push((cr.pos.y, Actor::Crate(cr)));
                }
            }
            let mut shown = std::collections::HashSet::new();
            for dr in &b.drops {
                if dr.death.is_some_and(|key| key.0==u64::MAX || !shown.insert(key)) { continue; }
                if visible.contains(dr.pos)
                    && vision_mask.is_none_or(|v| v.is_world_visible(dr.pos))
                {
                    actors.push((dr.pos.y, Actor::Drop(dr)));
                }
            }
            let local_human = setup.human();
            let viewer = if free_cam { None } else if active { local_human } else { watched };
            for (i, f) in b.fighters.iter().enumerate() {
                if let Some(f) = f
                    && !b.airborne(i)
                    && (game.drill().is_none()
                        || Rect::new(
                            visible.x - 32.,
                            visible.y - 32.,
                            visible.w + 64.,
                            visible.h + 64.,
                        )
                        .contains(f.pos))
                    && !viewer.is_some_and(|v| b.hidden_from(v, i))
                    && Some(i) != local_human
                    && f.hp > 0.
                {
                    if active_fog.is_some() && watched == Some(i) {
                        continue;
                    }
                    if game.drill().map_or_else(
                        || active_fog.is_some_and(|fog| !fog.can_see_point(board, f.pos)),
                        |_| !facility::seen(game, f.pos),
                    ) {
                        continue;
                    }
                    shadow(f.pos, (11. - f.lift() * 0.1).max(6.));
                    actors.push((
                        f.pos.y,
                        Actor::Rival(i, f, b.rules.battle().regen && f.is_regenerating(b.time)),
                    ));
                }
            }
        }
    }
    actors.extend(
        game.enemies
            .iter()
            .filter(|enemy| {
                active_scene.is_none_or(|vision| vision.can_see_point(obstacles, enemy.pos))
            })
            .map(|enemy| (enemy.pos.y, Actor::Enemy(enemy))),
    );
    if game.map == Map::Combat {
        actors.extend(
            obstacles
                .iter()
                .copied()
                .map(|obstacle| (obstacle.rect.bottom(), Actor::Obstacle(obstacle))),
        );
    }
    if let Some(d) = game.drill() {
        for t in &d.plates {
            if visible.overlaps(&Rect::new(t.pos.x - 20., t.pos.y - 36., 40., 44.))
                && facility::seen(game, t.pos)
            {
                actors.push((t.pos.y, Actor::Target(t, d.targets)));
            }
        }
    }
    if let Some(range) = &game.training {
        actors.push((TRAINING_BENCH_Y + 7.0, Actor::WeaponTable(range)));
        actors.push((TARGET_CONSOLE_POS.y + 5.0, Actor::TargetConsole));
        let target_bounds = Rect::new(
            visible.x - 18.0,
            visible.y - 10.0,
            visible.w + 36.0,
            visible.h + 34.0,
        );
        actors.extend(
            range
                .targets
                .iter()
                .filter(|target| {
                    target_bounds.contains(target.pos)
                        && active_scene
                            .is_none_or(|vision| vision.can_see_point(obstacles, target.pos))
                })
                .map(|target| (target.pos.y, Actor::Target(target, range.settings))),
        );
    }
    let mut crowns = Vec::new();
    let mut people = Vec::new();
    if active {
        people.push(player.pos);
    }
    if active_fog.is_none() && let Some(b) = &game.battle {
        air::cargo_layer(b, visible, true);
    }
    // Paint the rail under a jumping actor, over the feet of someone
    // standing against it, and always before fog masks unexplored water.
    let deck_rails = |under: bool| {
        let Some(b) = game.battle.as_ref() else { return; };
        for v in b.survival.iter().flat_map(|r| &r.boats) {
            if !visible.overlaps(&Rect::new(v.pos().x-266.,v.pos().y-266.,532.,532.))
                || (v.line.is_none() && vision_mask.is_some_and(|m|!m.is_world_visible(v.pos()))) {
                continue;
            }
            let jumping = v.line.is_some() && active && player.height > 6.
                && player.pos.distance_squared(v.pos()) < 266.*266.;
            if under == jumping {fleet::rail(v);}
        }
    };
    deck_rails(true);
    actors.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, actor) in actors {
        match actor {
            Actor::Player => draw_player(game, hero, weapons, ring_color, false),
            Actor::Rival(i, f, regen) => {
                people.push(f.pos);
                let (name, accent, is_enemy) = game.battle.as_ref().map_or_else(
                    || (crate::editor::IDS[i].to_owned(), crate::editor::ACCENTS[i], false),
                    |b| {
                        let viewer_team = if free_cam {
                            None
                        } else if game.has_live_player() {
                            match game.map {
                                Map::Skirmish(s) => s.human().map(|h| b.team_of(h)),
                                _ => None,
                            }
                        } else {
                            b.observed().map(|(k, _)| b.team_of(k))
                        };
                        (
                            fighter_display_name(b, i, language),
                            fighter_accent(b, i),
                            viewer_team.is_some_and(|vt| b.team_of(i) != vt),
                        )
                    },
                );
                let skin = game.battle.as_ref().map_or_else(
                    || crate::hero::HeroSkin::for_role(f.slot.role),
                    |b| if f.patrol.hp > 0 { b.slot_skins[i] } else { b.skin_of(i) },
                );
                draw_rival(
                    game, hero, weapons, accent, f, skin, &name, false, regen, is_enemy, game.time,
                );
            }
            Actor::Crate(cr) => draw_supply_crate(cr, game.time),
            Actor::Drop(dr) if dr.death.is_some() => draw_loot_cache(dr.pos,
                active && game.battle.as_ref().is_some_and(|b| b.loot_reachable(player.pos,dr.pos))),
            Actor::Drop(dr) => draw_ground_drop(weapons, gear, dr, game.time),
            Actor::Barricade(tile, kind, hp, seed) => {
                if game
                    .battle
                    .as_ref()
                    .is_some_and(|b| b.board.material_is(tile, b't'))
                {
                    crowns.push(tile);
                }
                if let Some(d) = game.drill() {
                    facility::wall(game, d, tile, kind, hp)
                } else {
                    if !(game.battle.as_ref().is_some_and(|b|matches!(b.board.side(),193|255|384)&&valley::wall(b,tile))){barricade(tile, kind, hp, seed, game.time)}
                }
            }
            Actor::Enemy(enemy) => creature(enemy, game.time),
            Actor::Obstacle(obstacle) => prop(obstacle, game.time),
            Actor::Target(target, settings) => practice_target(target, settings, game.time),
            Actor::WeaponTable(range) => {
                weapon_table(range, weapons, game.time, language, &player.profiles)
            }
            Actor::TargetConsole => target_console(game.can_use_target_console()),
        }
    }

    for bolt in &game.bolts {
        if vision_mask.is_some_and(|vision| !vision.is_world_visible(bolt.pos)) {
            continue;
        }
        projectile(bolt);
    }
    for bolt in &game.crossbow_bolts {
        if vision_mask.is_some_and(|vision| !vision.is_world_visible(bolt.pos)) {
            continue;
        }
        let dir = bolt.vel.normalize_or_zero();
        let side = dir.perp();
        let tip = bolt.pos - Vec2::Y * bolt.height;
        let tail = tip - dir * 10.5;
        let fletch = tail + dir * 2.2;
        draw_line(tail.x, tail.y, tip.x, tip.y, 1.8, INK);
        draw_line(tail.x, tail.y, tip.x, tip.y, 1.1, color_u8!(170, 184, 200, 255));
        draw_line(
            fletch.x - side.x * 1.8,
            fletch.y - side.y * 1.8,
            fletch.x + side.x * 1.8,
            fletch.y + side.y * 1.8,
            1.4,
            AQUA,
        );
        draw_circle(tip.x, tip.y, 1.2, IVORY);
    }
    for spear in throw_locations().filter_map(|location| match location {
        ThrowLocation::Flying(spear) => Some(spear),
        _ => None,
    }) {
        if vision_mask.is_some_and(|vision| !vision.is_world_visible(spear.tip)) {
            continue;
        }
        let origin = spear.tip - Vec2::Y * spear.height;
        let pose = HeldPose {
            offset: -spear.direction * thrown_tip(spear.kind),
            direction: spear.direction,
        };
        weapons.draw(spear.kind, origin, pose, spear.direction.x < 0.0, WHITE);
    }
    if let Some(b) = &game.battle {
        for t in &b.trails {
            let base = if t.is_player {
                GOLD
            } else {
                color_u8!(255, 62, 68, 255)
            };
            draw_visible_line(
                t.from - Vec2::Y * t.height,
                t.to - Vec2::Y * t.height,
                1.,
                Color {
                    a: (1. - t.age / 0.07).max(0.),
                    ..base
                },
                vision_mask,
                Some(t.height),
            );
        }
    }
    for trace in &game.tracers {
        let alpha = 1.0 - trace.age / TRACE_TIME;
        draw_visible_line(
            trace.from,
            trace.to,
            1.0,
            Color { a: alpha, ..GOLD },
            vision_mask,
            None,
        );
    }
    draw_carbine_effects(
        &game.carbine_effects,
        weapons,
        vision_mask,
        active.then(|| player.render_grip_origin()),
    );
    draw_active_grenades(active_grenades, vision_mask, game.time);
    draw_blast_effects(active_grenades, vision_mask);
    for spark in &game.sparks {
        if vision_mask.is_some_and(|vision| {
            !vision.is_world_visible(spark.pos)
                && !vision.is_world_visible(spark.pos + Vec2::Y * 8.0)
        }) {
            continue;
        }
        let color = match spark.kind {
            SparkKind::Player => AQUA,
            SparkKind::Enemy => CORAL,
            SparkKind::Dust => MUTED,
        };
        let color = Color {
            a: (spark.life * 4.0).min(0.95),
            ..color
        };
        let size = if spark.life > 0.23 { 2.0 } else { 1.0 };
        rect(spark.pos.x, spark.pos.y, size, size, color);
    }
    let popup_max_x = match game.map {
        Map::Skirmish(setup) => setup.board.size(),
        Map::Combat => WIDTH,
        Map::Training => f32::INFINITY,
    };
    for popup in &game.damage_popups {
        if vision_mask.is_some_and(|vision| !vision.is_world_visible(popup.origin + Vec2::Y * 10.0))
        {
            continue;
        }
        damage_popup(popup, popup_max_x);
    }

    deck_rails(false);
    if let Some(fog) = active_fog {
        fog_renderer.draw(fog);
        let arrival = fog_renderer.touchdown.as_ref().and_then(|(approach, texture)| {
            let b = game.battle.as_ref()?;
            let r = b.survival.as_ref()?;
            (active && r.seed == approach.seed && b.inventory_owner() == Some(approach.slot)
                && b.board.survey() == Some(approach.survey)
                && (0.0..3.).contains(&(game.time - approach.time))).then_some((approach, texture))
        });
        if let Some((approach, texture)) = arrival {
            approach.draw(fog, game.time, texture);
        } else {
            fog_renderer.touchdown = None;
        }
        if let Some(b) = &game.battle {
            air::cargo_layer(b, visible, true);
        }
        let observer_pos = if active {
            draw_player(game, hero, weapons, ring_color, true);
            Some(player.pos)
        } else if let Some(i) = watched
            && let Some(b) = &game.battle
            && let Some(f) = b.fighters[i].as_ref().filter(|f| f.hp > 0.)
        {
            draw_rival(
                game,
                hero,
                weapons,
                fighter_accent(b, i),
                f,
                if f.patrol.hp > 0 { b.slot_skins[i] } else { b.skin_of(i) },
                &fighter_display_name(b, i, language),
                true,
                b.rules.battle().regen && f.is_regenerating(b.time),
                false,
                game.time,
            );
            Some(f.pos)
        } else {
            None
        };
        if let Map::Skirmish(setup) = game.map
            && let Some(obs_pos) = observer_pos
        {
            use crate::editor::board::*;
            let board = game.battle.as_ref().map_or(&setup.board, |b| &b.board);
            let max_tile = board.side() as f32 - 1.0;
            let min_tx = ((obs_pos.x - 24.0) / TILE).floor().max(0.0) as i32;
            let max_tx = ((obs_pos.x + 24.0) / TILE).floor().min(max_tile) as i32;
            let min_ty = (obs_pos.y / TILE).floor().max(0.0) as i32;
            let max_ty = ((obs_pos.y + 44.0) / TILE).floor().min(max_tile) as i32;
            for ty in min_ty..=max_ty {
                for tx in min_tx..=max_tx {
                    let tile = ivec2(tx, ty);
                    let bottom = if board.is_tree(tile) {
                        ty as f32 * TILE + 29.0
                    } else {
                        (ty + 1) as f32 * TILE
                    };
                    let kind = board.cell_kind(tile);
                    if bottom > obs_pos.y && kind.is_obstacle() && fog.is_tile_visible(tile) {
                        let hp = game
                            .battle
                            .as_ref()
                            .map_or_else(|| board.obstacle_max_hp(tile), |b| b.obstacle_hp(tile));
                        if let Some(d) = game.drill() {
                            facility::wall(game, d, tile, kind, hp)
                        } else {
                            if !(game.battle.as_ref().is_some_and(|b| matches!(board.side(),193|255|384)&&valley::wall(b,tile))){barricade(tile, kind, hp, setup.seed, game.time);}
                        }
                    }
                }
            }
        }
    } else if let Some(vision) = active_scene {
        fog_renderer.draw_scene(vision);
        if active {
            draw_player(game, hero, weapons, ring_color, true);
            if game.map == Map::Combat {
                for &obstacle in obstacles {
                    if obstacle.rect.bottom() > player.pos.y
                        && player.pos.y >= obstacle.rect.y - 32.0
                        && player.pos.x >= obstacle.rect.x - 18.0
                        && player.pos.x <= obstacle.rect.right() + 18.0
                    {
                        prop(obstacle, game.time);
                    }
                }
            } else if let Some(range) = &game.training {
                if TRAINING_BENCH_Y + 7.0 > player.pos.y && player.pos.y >= TRAINING_BENCH_Y - 26.0
                {
                    weapon_table(range, weapons, game.time, language, &player.profiles);
                }
                if TARGET_CONSOLE_POS.y + 5.0 > player.pos.y
                    && player.pos.y >= TARGET_CONSOLE_POS.y - 24.0
                    && (player.pos.x - TARGET_CONSOLE_POS.x).abs() <= 24.0
                {
                    target_console(game.can_use_target_console());
                }
            }
        }
    }
    for t in crowns {
        valley::canopy(game.battle.as_ref().is_some_and(|b|b.board.snow(t)),t, &people);
    }
    draw_smoke_clouds(game, active_grenades, vision_mask, game.time);
    if let Some(b) = &game.battle {
        air::cargo_layer(b, visible, false);
    }

    if game.can_use_target_console() {
        pickup_hint(TARGET_CONSOLE_POS - Vec2::Y * 33.0);
    } else if active
        && let Some(b) = &game.battle
        && let Some((pos, _)) = b.nearest_interactable(player.pos)
    {
        if player.inventory.pickup_blocked_until > b.time || b.drops.iter().any(|d| d.death.is_some() && d.pos == pos) {
            let bag_full = player.inventory.pickup_blocked_until > b.time;
            let inv_key = inventory_key_label();
            let hint_owned = match language {
                Language::English => format!("{inv_key} LOOT"),
                Language::SimplifiedChinese => format!("{inv_key} 搜刮"),
            };
            let air_hint = b.nearby_airdrop(player.pos);
            let pos = if air_hint { pos - Vec2::Y * 8. } else { pos };
            let hint = if air_hint {
                language.text("F / TAB  AIRDROP", "F / TAB 搜刮空投")
            } else {
                hint_owned.as_str()
            };
            let w = width(hint, 0.68);
            let pill = Rect::new((pos.x - w * 0.5 - 4.).round(), (pos.y - 29.).round(), (w + 8.).round(), 11.);
            draw_rectangle(pill.x, pill.y, pill.w, pill.h, color_u8!(13, 17, 23, 188));
            draw_hairline_rect(pill, BORDER_SUBTLE);
            label(hint, (pos.x - w * 0.5).round(), (pos.y - 26.5).round(), 0.68, ACCENT_GOLD);
            if bag_full {
                let ftxt = language.text("BAG FULL", "背包已满");
                let fw = width(ftxt, 0.58);
                let fpill = Rect::new((pos.x - fw * 0.5 - 3.).round(), (pos.y - 17.).round(), (fw + 6.).round(), 9.5);
                draw_rectangle(fpill.x, fpill.y, fpill.w, fpill.h, color_u8!(13, 17, 23, 210));
                draw_hairline_rect(fpill, SEMANTIC_DANGER);
                label(ftxt, (pos.x - fw * 0.5).round(), (pos.y - 15.).round(), 0.58, SEMANTIC_DANGER);
            }
        } else if let Some(text) = game.online_interact {
            let w = width(text, 0.68);
            draw_circle_lines(
                pos.x,
                pos.y,
                crate::editor::combat::INTERACT_RADIUS,
                0.7,
                with_alpha(ACCENT_GOLD, 0.6),
            );
            let pill = Rect::new((pos.x - w * 0.5 - 3.5).round(), (pos.y - 19.).round(), (w + 7.).round(), 11.);
            draw_rectangle(pill.x, pill.y, pill.w, pill.h, color_u8!(13, 17, 23, 188));
            draw_hairline_rect(pill, BORDER_SUBTLE);
            label(text, (pos.x - w * 0.5).round(), (pos.y - 16.5).round(), 0.68, ACCENT_GOLD);
        } else {
            let pulse = 0.45 + 0.35 * (game.time * 5.0).sin();
            draw_circle_lines(pos.x, pos.y, 8.0 + pulse * 1.5, 1.0, with_alpha(GOLD, pulse));
            pickup_hint(pos + vec2(12.0, -24.0));
        }
    } else if let Some((pos, _)) = game
        .training
        .as_ref()
        .and_then(|range| range.armor_stand_near(player.pos, player.height))
    {
        pickup_hint(pos - Vec2::Y * 18.0);
    } else if let Some((pos, _)) = game
        .training
        .as_ref()
        .and_then(|range| range.backpack_stand_near(player.pos, player.height))
    {
        pickup_hint(pos - Vec2::Y * 18.0);
    } else if let Some((pos, _)) = game
        .training
        .as_ref()
        .and_then(|range| range.ammo_rack_near(player.pos, player.height))
    {
        pickup_hint(pos - Vec2::Y * 18.0);
    } else if let Some((pos, _)) = game
        .training
        .as_ref()
        .and_then(|range| range.attachment_stand_near(player.pos, player.height))
    {
        pickup_hint(pos - Vec2::Y * 18.0);
    } else if let Some((pos, pickup)) = game
        .training
        .as_ref()
        .and_then(|range| range.pickup_near(player.pos, player.height, game.time))
    {
        let lift = if matches!(pickup, Pickup::Bench(_)) {
            33.0
        } else {
            18.0
        };
        pickup_hint(pos - Vec2::Y * lift);
    } else if let Some((_, grip)) = game.combat_pickup() {
        pickup_hint(grip - Vec2::Y * 16.0);
    }
    if active && let Some((gkind, target)) = game.grenade_preview {
        draw_grenade_preview(game, gkind, target);
    }
    if game.dev_overlay.show_sound_waves && !game.sound_waves.is_empty() {
        draw_sound_waves(game);
    }
}

fn draw_player(
    game: &Game,
    hero: &HeroArt,
    weapons: &WeaponSprites,
    ring_color: Color,
    include_base: bool,
) {
    let player = &game.player;
    let feet = player.pos.round();
    let hidden = game.battle.as_ref().and_then(|b|b.human()).is_some_and(|f|!f.diving && f.concealed());
    if include_base
        && !game
            .battle
            .as_ref()
            .is_some_and(|b| b.aboard(player.pos) || b.board.deep(player.pos))
    {
        if hidden {
            // Minimal subtle dashed foot ring when concealed in tall grass.
            let segs = 12usize;
            let ring_col = with_alpha(TEXT_PRIMARY, 0.45);
            for i in 0..segs {
                let a0 = i as f32 * std::f32::consts::TAU / segs as f32;
                let a1 = a0 + std::f32::consts::TAU / (segs as f32 * 2.1);
                let p0 = vec2(feet.x + a0.cos() * AIM_RING.x, feet.y + a0.sin() * AIM_RING.y);
                let p1 = vec2(feet.x + a1.cos() * AIM_RING.x, feet.y + a1.sin() * AIM_RING.y);
                draw_line(p0.x, p0.y, p1.x, p1.y, 1.0, ring_col);
            }
        } else {
            shadow(player.pos, 12.0 - player.height * 0.1);
            draw_ellipse_lines(feet.x, feet.y, AIM_RING.x, AIM_RING.y, 0.0, 3.0, INK);
            draw_ellipse_lines(feet.x, feet.y, AIM_RING.x, AIM_RING.y, 0.0, 1.0, ring_color);
            // Boost Tier 3/4 subtle warm-amber dash ticks around foot ring while running.
            if player.inventory.treatment.boost_tier() >= 3
                && player.animation.frame().row as u8 == 2
            {
                let speed_col = with_alpha(color_u8!(255, 162, 54, 255), 0.78);
                let phase = game.time * 8.0;
                for i in 0..6 {
                    let a = phase + i as f32 * (std::f32::consts::TAU / 6.0);
                    let r_in_x = AIM_RING.x + 2.0;
                    let r_in_y = AIM_RING.y + 1.4;
                    let r_out_x = AIM_RING.x + 4.4;
                    let r_out_y = AIM_RING.y + 3.0;
                    draw_line(
                        feet.x + a.cos() * r_in_x,
                        feet.y + a.sin() * r_in_y,
                        feet.x + a.cos() * r_out_x,
                        feet.y + a.sin() * r_out_y,
                        1.0,
                        speed_col,
                    );
                }
            }
        }
    }
    let origin = player.render_grip_origin();
    if player.weapon == Some(WeaponKind::Saber) {
        saber_trail(
            origin,
            player.aim,
            &player.dagger,
            player.profiles.saber.value(MeleeField::Reach),
        );
    } else if let Some(opacity) = player.dagger.trail() {
        dagger_trail(
            origin,
            player.aim,
            opacity,
            player.profiles.dagger.value(MeleeField::Reach),
        );
    }
    let tint = if hidden { ghost_tint() } else if player.diving {color_u8!(104,204,222,105)} else if player.invulnerable > 0.0 && (player.invulnerable * 16.0) as u32 % 2 == 1 {
        color_u8!(255, 173, 180, 148)
    } else {
        WHITE
    };
    let in_deep = game
        .battle
        .as_ref()
        .is_some_and(|b| !b.aboard(player.pos) && b.board.deep(player.pos) && player.height <= 0.25);
    let in_shallow = !in_deep
        && game
            .battle
            .as_ref()
            .is_some_and(|b| !b.aboard(player.pos) && b.board.shallow(player.pos));
    let shallow_submerge = if in_shallow {
        (4.5 - player.height).max(0.0)
    } else {
        0.0
    };
    if in_deep {
        hero.wade(
            game.player_skin,
            &player.animation,
            feet,
            player.facing_left,
            tint,
        );
        valley::wake(feet, game.time);
    } else if shallow_submerge > 0.25 {
        hero.wade_depth(
            game.player_skin,
            &player.animation,
            origin + Vec2::Y * GRIP_HEIGHT,
            player.facing_left,
            tint,
            shallow_submerge,
        );
        valley::shallow_wake(feet, game.time);
    } else {
        hero.draw_skin(
            game.player_skin,
            &player.animation,
            origin + Vec2::Y * GRIP_HEIGHT,
            player.facing_left,
            tint,
        );
    }
    if player.diving {
        for i in 0..3 {let phase=(game.time*0.8+i as f32/3.).fract();draw_circle_lines(feet.x+4.*(phase*6.).sin(),feet.y-phase*22.,1.+phase,0.6,AQUA);}
        return;
    }
    let grip_origin = origin + game.player_skin.grip_offset(player.facing_left);
    let draw_drop = if player.is_switching() {
        Vec2::Y * ((1.0 - player.switch_progress()) * 4.5).round()
    } else {
        Vec2::ZERO
    };
    if let Some(kind) = player.weapon
        && !player.loadout.reserved(player.loadout.active)
        && match kind {
            WeaponKind::Spear => matches!(game.spear_location, ThrowLocation::Carried),
            WeaponKind::Dagger => matches!(game.dagger_location, ThrowLocation::Carried),
            _ => true,
        }
    {
        let pose = player.weapon_pose(kind);
        draw_held(
            weapons,
            kind,
            player.loadout.active_attachments(),
            crate::carbine::aligned_grip(
                origin,
                game.player_skin,
                player.facing_left,
                kind,
                player.loadout.active_attachments(),
                pose,
            ) + draw_drop,
            pose,
            player.facing_left,
            tint,
            Some(&player.carbine),
            Some(&player.shotgun),
            Some(&player.crossbow),
        );
    } else if let Some((gkind, _)) = player.active_throwable() {
        let lit = player.grenade_hand.aiming || player.grenade_hand.pin_pulled;
        draw_grenade_icon(
            gkind,
            grip_origin + draw_drop + player.aim * 7.0,
            lit,
            game.time,
        );
    }
    if game.is_player_burning() {
        draw_burning_fx(player.pos - Vec2::Y * player.height, game.time);
    }
    aim_triangle(feet, player.aim, CORAL);
    if let Some(b) = &game.battle
        && let Some(hf) = b.human()
        && hf.invuln_timer > 0.
    {
        draw_invuln_shield(player.pos, player.height, hf.invuln_timer, game.time);
    }
}

fn draw_invuln_shield(pos: Vec2, lift: f32, timer: f32, time: f32) {
    let blink = timer > 0.9 || ((time * 12.0) as u32).is_multiple_of(2);
    if !blink {
        return;
    }
    let pulse = 0.55 + 0.30 * (time * 8.0).sin();
    let center = (pos - Vec2::Y * (lift + 7.0)).round();
    draw_ellipse_lines(
        center.x,
        center.y,
        12.0,
        11.0,
        0.0,
        1.5,
        Color { a: pulse, ..AQUA },
    );
    draw_ellipse_lines(
        pos.x.round(),
        pos.y.round(),
        AIM_RING.x + 2.0,
        AIM_RING.y + 1.5,
        0.0,
        1.0,
        Color { a: pulse * 0.8, ..IVORY },
    );
}

fn draw_supply_crate(cr: &crate::editor::combat::SupplyCrate, time: f32) {
    let p = cr.pos.round();
    shadow(p, 11.0);
    rect(p.x - 8.0, p.y - 10.0, 16.0, 12.0, INK);
    rect(p.x - 7.0, p.y - 9.0, 14.0, 4.0, GOLD);
    rect(
        p.x - 7.0,
        p.y - 5.0,
        14.0,
        6.0,
        color_u8!(104, 72, 42, 255),
    );
    rect(p.x - 7.0, p.y - 5.0, 14.0, 1.0, IVORY);
    let beacon = 0.55 + 0.45 * (time * 5.0 + cr.id as f32).sin();
    rect(
        p.x - 2.0,
        p.y - 7.0,
        4.0,
        3.0,
        Color { a: beacon, ..AQUA },
    );
}

/// Canvas straps, recessed carry handle and two brass toggle catches.
pub fn draw_loot_cache(pos: Vec2, near: bool) {
    const PIXELS: [&[u8]; 16] = [
        b"   ##############   ",
        b"  #hhhhhhhhhhhhhh#  ",
        b" #ttDsTTTTTTTTsDtt# ",
        b" #tTDsD######DsDTt# ",
        b"#mmmDsTddddddTsDmmm#",
        b"#ssdDsTTTTTTTTsDdss#",
        b"#s#D##DDDDDDDD##D#s#",
        b"###DhhD######DhhD###",
        b"#sdDggDllllllDggDds#",
        b"#dlDgDDlgggglDDgDld#",
        b"#dlD##DlggDglD##Dld#",
        b"#ddDDsddddddddsDDdd#",
        b"#mmmDsddddddddsDmmm#",
        b"#sDsDsDDDDDDDDsDsDs#",
        b"#DgDDDDDDDDDDDDDDgD#",
        b" ################## ",
    ];
    let p = pos.round();
    shadow(p + vec2(0., 1.), 12.);
    for (y, row) in PIXELS.iter().enumerate() {
        for (x, px) in row.iter().enumerate() {
            let rgb = match px {
                b'#' => 0x171b21,
                b'D' => 0x303635,
                b'd' => 0x51573f,
                b'l' => 0x696d50,
                b's' => 0x525e60,
                b'm' => 0xaab6ac,
                b'T' => 0xa98d5d,
                b't' => 0x79674a,
                b'h' => 0xebc582,
                b'g' => 0xc78c41,
                _ => continue,
            };
            rect(
                p.x + x as f32 - 10.,
                p.y + y as f32 - 13.,
                1.,
                1.,
                Color::from_hex(rgb),
            );
        }
    }
    if near {
        for i in 0..3 {
            rect(
                p.x - 3. + i as f32,
                p.y - 17. + i as f32,
                6. - 2. * i as f32,
                1.,
                GOLD,
            );
        }
    }
}

fn draw_ground_drop(
    weapons: &WeaponSprites,
    gear: &GearSprites,
    dr: &crate::editor::combat::GroundDrop,
    time: f32,
) {
    let hop_dur = 0.35_f32;
    let (ground, lift) = if dr.age < hop_dur {
        let t = (dr.age / hop_dur).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - t) * (1.0 - t);
        (
            dr.origin.lerp(dr.pos, ease),
            (t * std::f32::consts::PI).sin() * 14.0,
        )
    } else {
        (dr.pos, 0.0)
    };
    let bob = (time * 3.5 + dr.id as f32).sin() * 1.2;
    let p = (ground - Vec2::Y * (4.0 + bob + lift)).round();
    shadow(ground, (9.0 - lift * 0.2).max(5.0));
    match dr.item {
        DropItem::Slot(entry) => draw_slot_entry_drop(weapons, entry, p, Vec2::X, time),
        DropItem::Armor(vest) => gear.draw_armor(vest.level, p, vec2(12.0, 12.0), WHITE),
        DropItem::Backpack(kind) => gear.draw_backpack(kind, p, vec2(12.0, 12.0), WHITE),
        DropItem::Ammo { caliber, .. } => gear.draw_ammo(caliber, p, vec2(11.0, 11.0), WHITE),
        DropItem::Med(m,_)=>crate::inventory_ui::medical_icon(p,m),
        DropItem::Attachment(kind) => gear.draw_attachment(kind, p, vec2(11.0, 11.0), WHITE),
    }
    if dr.ttl == f32::MAX {
        return;
    }
    let frac = (dr.ttl / crate::editor::combat::GROUND_DROP_TTL).clamp(0.0, 1.0);
    rect(ground.x - 7.0, ground.y + 3.0, 14.0, 2.0, INK);
    rect(
        ground.x - 6.0,
        ground.y + 3.0,
        12.0 * frac,
        1.0,
        if dr.ttl < 3.0 { CORAL } else { AQUA },
    );
}

fn armor_width(armor: ArmorState, span: f32) -> Option<f32> {
    armor
        .is_intact()
        .then(|| (span * armor.durability_ratio()).max(1.).min(span))
}
fn armor_strip(armor: ArmorState, x: f32, y: f32, span: f32, h: f32) {
    if let Some(fill) = armor_width(armor, span) {
        let tier_col = match armor.level {
            ArmorLevel::None => TEXT_MUTED,
            ArmorLevel::Lv1 => color_u8!(198, 214, 226, 255),
            ArmorLevel::Lv2 => color_u8!(108, 196, 216, 255),
            ArmorLevel::Lv3 => color_u8!(230, 180, 80, 255),
        };
        draw_rectangle(x, y, span, h, color_u8!(12, 16, 22, 195));
        draw_rectangle(x, y, fill, h, tier_col);
        draw_rectangle_lines(
            x - 0.5,
            y - 0.5,
            span + 1.0,
            h + 1.0,
            0.5,
            color_u8!(12, 16, 22, 220),
        );
    }
}

fn ghost_tint()->Color { color_u8!(139,255,212,108) }
#[test]
fn concealed_body_and_weapon_tint(){assert!((0.35..0.55).contains(&ghost_tint().a));}
fn draw_rival(
    game: &Game,
    hero: &HeroArt,
    weapons: &WeaponSprites,
    accent: Color,
    f: &crate::editor::combat::Fighter,
    skin: crate::hero::HeroSkin,
    name: &str,
    include_shadow: bool,
    regenerating: bool,
    is_enemy: bool,
    time: f32,
) {
    let lift = f.lift();
    if include_shadow {
        shadow(f.pos, (11. - lift * 0.1).max(6.));
    }
    let feet = f.pos.round();
    if !game.battle.as_ref().is_some_and(|b|b.aboard(f.pos)){
    draw_ellipse_lines(
        feet.x,
        feet.y,
        AIM_RING.x * 0.85,
        AIM_RING.y * 0.85,
        0.0,
        1.0,
        Color { a: 0.72, ..accent },
    );
    }
    let body_feet = (f.pos - Vec2::Y * lift).round();
    let origin = (f.pos - Vec2::Y * (GRIP_HEIGHT + lift)).round();
    let left = f.facing.x < 0.;
    let tint = if f.flash > 0. {
        color_u8!(255, 134, 133, 255)
    } else if skin != crate::hero::HeroSkin::Default {
        WHITE
    } else {
        Color::new(
            0.48 + accent.r * 0.52,
            0.48 + accent.g * 0.52,
            0.48 + accent.b * 0.52,
            1.,
        )
    };
    let wet = game
        .battle
        .as_ref()
        .is_some_and(|b| !b.aboard(f.pos) && b.board.deep(f.pos) && lift <= 0.25);
    let shallow = !wet && game.battle.as_ref().is_some_and(|b| !b.aboard(f.pos) && b.board.shallow(f.pos));
    let shallow_submerge = if shallow {
        (4.5 - lift).max(0.0)
    } else {
        0.0
    };
    let tint=if !is_enemy && !f.diving && f.concealed() {
        ghost_tint()
    } else if f.diving {
        color_u8!(104, 204, 222, 105)
    } else {
        tint
    };
    if is_enemy
        && !wet
        && shallow_submerge <= 0.25
        && game
            .battle
            .as_ref()
            .is_none_or(|b| b.rules.battle().enemy_outline)
    {
        hero.draw_outline_skin(
            skin,
            &f.animation,
            body_feet,
            left,
            color_u8!(255, 42, 42, 248),
        );
    }
    if wet {
        hero.wade(skin, &f.animation, feet, left, tint);
        valley::wake(feet, time);
    } else {
        if shallow_submerge > 0.25 {
            hero.wade_depth(skin, &f.animation, body_feet, left, tint, shallow_submerge);
            valley::shallow_wake(feet, time);
        } else {
            hero.draw_skin(skin, &f.animation, body_feet, left, tint);
        }
        // Separate radio ring (feet.y - 44) and overhead heal bar (feet.y - 36) so they never overlap.
        if f.patrol.radio > 0. {
            let t = f.patrol.radio;
            draw_circle_lines(
                feet.x,
                feet.y - 44.,
                3. + (1. - t) * 7.,
                1.,
                Color::new(1., 0.75, 0.3, t),
            );
            draw_circle(feet.x, feet.y - 44., 1.5, GOLD);
        }
        if f.patrol.hp > 0 && (f.patrol.treating || f.inventory.treatment.using.is_some()) {
            draw_rectangle(feet.x - 10., feet.y - 38., 20., 8., color_u8!(5, 20, 25, 215));
            draw_rectangle(feet.x - 7., feet.y - 35., 6., 2., AQUA);
            draw_rectangle(feet.x - 5., feet.y - 37., 2., 6., AQUA);
            if let Some((_, _, left, total)) = f.inventory.treatment.using {
                let frac = (1. - left as f32 / total.max(1) as f32).clamp(0.0, 1.0);
                draw_rectangle(feet.x, feet.y - 35., 8. * frac, 2., GOLD);
            }
        }
    }
    let grip_origin = origin + skin.grip_offset(left);
    if f.active_item() == Some(SlotItem::Weapon(WeaponKind::Saber)) {
        saber_trail(
            grip_origin,
            f.facing,
            &f.dagger,
            crate::bots::sdk::active_tuning_and_profiles()
                .1
                .saber
                .value(MeleeField::Reach),
        );
    }
    match f.active_item() {
        Some(SlotItem::Weapon(kind)) => draw_held(
            weapons,
            kind,
            f.loadout.active_attachments(),
            crate::carbine::aligned_grip(
                origin,
                skin,
                left,
                kind,
                f.loadout.active_attachments(),
                f.pose(),
            ),
            f.pose(),
            left,
            tint,
            f.gun(),
            f.shotgun(),
            f.bow(),
        ),
        Some(SlotItem::Throwable(gkind)) => {
            draw_grenade_icon(gkind, grip_origin + f.facing * 7.0, false, time);
        }
        None => {}
    }
    if f.burn.is_burning() {
        draw_burning_fx(f.pos - Vec2::Y * lift, time);
    }
    if is_enemy
        && game
            .battle
            .as_ref()
            .is_some_and(|b| !b.rules.battle().enemy_status)
    {
        return;
    }
    let y = f.pos.y - lift - 36.;
    rect(f.pos.x - 9., y, 18., 3., INK);
    rect(
        f.pos.x - 8.,
        y + 1.,
        16. * f.hp / crate::editor::combat::max_hp(),
        1.,
        if regenerating { AQUA } else { accent },
    );
    if f.armor.is_intact() {
        armor_strip(f.armor, f.pos.x - 8., y + 3., 16., 1.);
        draw_armor_vest_icon(vec2(f.pos.x + 11., y - 2.), 6., f.armor);
    }
    let tag_scale = (76.0 / width(name, 1.).max(1.)).clamp(0.48, 0.70);
    let tw = width(name, tag_scale);
    let th = crate::pixel_text::height(name, tag_scale).max(5.0);
    let armor_clearance = if f.armor.is_intact() { 4.0 } else { 2.0 };
    outlined_label(
        name,
        (f.pos.x - tw * 0.5).round(),
        (y - th - armor_clearance).round(),
        tag_scale,
        accent,
    );
    if f.invuln_timer > 0. {
        draw_invuln_shield(f.pos, lift, f.invuln_timer, get_time() as f32);
    }
}

fn draw_visible_line(
    from: Vec2,
    to: Vec2,
    thickness: f32,
    color: Color,
    fog: Option<WorldVision<'_>>,
    ground_offset: Option<f32>,
) {
    // Grade the existing tracer inside its visibility segments. No extra geometry in fog.
    let segment = |a: Vec2, z: Vec2, fraction: f32| {
        let alpha = color.a * (0.56 + 0.44 * fraction);
        draw_line(a.x, a.y, z.x, z.y, thickness, Color { a: alpha, ..color });
    };
    let Some(fog) = fog else {
        let split = from.lerp(to, 0.65);
        segment(from, split, 0.25);
        segment(split, to, 1.);
        return;
    };
    let steps = (from.distance(to) / 6.0).ceil().max(1.0) as usize;
    let mut prev = from;
    for step in 1..=steps {
        let next = from.lerp(to, step as f32 / steps as f32);
        let mid = prev.midpoint(next);
        let visible = match ground_offset {
            Some(offset) => fog.is_world_visible(mid + Vec2::Y * offset),
            None => fog.is_world_visible(mid) || fog.is_world_visible(mid + Vec2::Y * GRIP_HEIGHT),
        };
        if visible {
            segment(prev, next, step as f32 / steps as f32);
        }
        prev = next;
    }
}

fn draw_held(
    weapons: &WeaponSprites,
    kind: WeaponKind,
    kit: crate::attachments::WeaponAttachments,
    origin: Vec2,
    pose: HeldPose,
    left: bool,
    tint: Color,
    gun: Option<&crate::carbine::Carbine>,
    shotgun: Option<&crate::shotgun::Shotgun>,
    crossbow: Option<&crate::crossbow::Crossbow>,
) {
    let origin = if kind.magazine_fed()
        && let Some(g) = gun
        && !g.loading_singly
        && let Some(t) = g.reload_progress()
    {
        origin + crate::carbine::reload_offset(kind, left, t)
    } else {
        origin
    };
    if kind == WeaponKind::S686
        && let Some(g) = gun
        && let Some(t) = g.reload_progress()
    {
        let missing = g.effective_capacity().saturating_sub(g.rounds());
        let available = g.reserve.unwrap_or(2).min(2) as u8;
        weapons.draw_break_action(kit, origin, pose, left, tint, t, missing.min(available));
        return;
    }
    if let Some(g) = gun
        && kind.magazine_art().is_some()
        && g.magazine_detached()
    {
        weapons.draw_without_magazine(kind, kit, origin, pose, left, tint);
        if let Some(progress) = g.magazine_insertion() {
            let travel = if g.group == "smgs" { 12. } else { 7. };
            let (center, angle) = crate::carbine::magazine_pose(
                kind.magazine_art().unwrap(),
                origin,
                pose,
                left,
                travel * (1. - progress),
            );
            weapons.draw_magazine(
                kind, kit.get(crate::attachments::AttachmentSlot::Magazine),
                left, center, angle, tint,
            );
        }
    } else {
        weapons.draw_kit(kind, kit, origin, pose, left, tint);
    }
    if kind == WeaponKind::Crossbow
        && let Some(cb) = crossbow
    {
        draw_crossbow_rig(origin, pose, left, cb, tint);
    } else if kind.magazine_fed()
        && let Some(g) = gun
    {
        if let Some(pull) = g.bolt_pull() {
            let rail = pose.direction;
            let side = rail.perp() * if left { -1. } else { 1. };
            let stem = origin + pose.offset + rail * (6. - 5. * pull) - side * 2.;
            let knob = stem + side * (2.5 + pull);
            draw_line(stem.x, stem.y, knob.x, knob.y, 2., MUTED);
            draw_circle(knob.x, knob.y, 1.3, IVORY);
        }
        if (kind.magazine_art().is_none() || g.loading_singly)
            && let Some(t) = g.reload_progress()
        {
            draw_reload_motion(origin, pose, left, g.group, t, g.loading_singly);
        }
    } else if kind == WeaponKind::Shotgun
        && let Some(t) = shotgun.and_then(|g| g.reload_progress())
    {
        draw_reload_motion(origin, pose, left, "shotguns", t, true);
    }
}

fn draw_crossbow_rig(
    origin: Vec2,
    pose: HeldPose,
    left: bool,
    cb: &crate::crossbow::Crossbow,
    tint: Color,
) {
    let rail = pose.direction.normalize_or_zero();
    let side = rail.perp() * if left { -1.0 } else { 1.0 };
    let pivot = origin + pose.offset;
    let pull = cb.draw_pull_ratio();
    let vib = cb.fire_vibration();
    let flex = pull * 1.1;
    let limb_fwd = 5.0 - flex * 0.7;
    let limb_span = 5.2 - flex * 0.4;
    let top_tip = pivot + rail * limb_fwd - side * limb_span;
    let bot_tip = pivot + rail * limb_fwd + side * limb_span;
    let twang = if vib > 0.0 {
        (vib * 44.0).sin() * vib * 1.5
    } else {
        0.0
    };
    let nock = pivot + rail * (4.3 - pull * 5.2 + twang);
    let string_col = Color::new(
        IVORY.r * tint.r,
        IVORY.g * tint.g,
        IVORY.b * tint.b,
        0.92 * tint.a,
    );
    draw_line(top_tip.x, top_tip.y, nock.x, nock.y, 1.0, string_col);
    draw_line(nock.x, nock.y, bot_tip.x, bot_tip.y, 1.0, string_col);

    // Draw loaded bolt (or fresh bolt sliding onto rail during reload)
    let bolt_slide = if cb.rounds > 0 {
        Some(1.0)
    } else {
        cb.reload_progress().map(|p| ((p - 0.35) / 0.65).clamp(0.0, 1.0))
    };
    if let Some(slide) = bolt_slide.filter(|s| *s > 0.02) {
        let rear = pivot + rail * (-0.5 + (1.0 - slide) * 2.5);
        let tip = rear + rail * 13.5;
        let fletch = rear + rail * 1.5;
        let fletch_col = Color::new(0.38 * tint.r, 0.84 * tint.g, 0.94 * tint.b, tint.a);
        let shaft_col = Color::new(0.28 * tint.r, 0.34 * tint.g, 0.42 * tint.b, tint.a);
        draw_line(rear.x, rear.y, tip.x, tip.y, 1.3, shaft_col);
        draw_line(
            fletch.x - side.x * 1.6,
            fletch.y - side.y * 1.6,
            fletch.x + side.x * 1.6,
            fletch.y + side.y * 1.6,
            1.4,
            fletch_col,
        );
        let tip_col = Color::new(0.88 * tint.r, 0.94 * tint.g, 1.0 * tint.b, tint.a);
        draw_line(tip.x - rail.x * 2.0, tip.y - rail.y * 2.0, tip.x, tip.y, 2.0, tip_col);
    }
}

fn pickup_hint(pos: Vec2) {
    let Vec2 { x, y } = pos.round();
    let r = Rect::new(x - 5.0, y, 11.0, 12.0);
    draw_rectangle(r.x, r.y, r.w, r.h, color_u8!(13, 17, 23, 188));
    draw_hairline_rect(r, BORDER_SUBTLE);
    label("F", x - 2.0, y + 2.0, 0.92, ACCENT_GOLD);
}

pub fn draw_ui(
    game: &Game,
    weapons: &WeaponSprites,
    paused: bool,
    pointer_ui: (Option<Vec2>, Vec2),
    world_view: MapView,
    language: Language,
    hud_binds: (bool, &KeyBindings),
    ping_wheel: &PingWheelUi,
    spectator_ui: (bool, f32),
    minimap_cache: &mut MinimapCache,
    result_ui: ResultScreenState,
) {
    let (cursor, pointer) = pointer_ui;
    let (show_map, keybinds) = hud_binds;
    set_inventory_key_label(keybinds.get(BindAction::Inventory).label(language));
    let (free_cam, spec_zoom) = spectator_ui;
    let (bag_open, map_open) = hud_overlay_state();
    let map_key_label = keybinds.get(BindAction::Map).label(language);
    let picking_respawn_overlay = game
        .battle
        .as_ref()
        .is_some_and(|b| b.human_respawn_remaining().is_some());
    if !paused && !matches!(game.phase, Phase::Won | Phase::Lost) && !picking_respawn_overlay {
        let veil = game.smoke_veil.clamp(0.0, 1.0);
        if veil > 0.005 {
            let smooth = veil * veil * (3.0 - 2.0 * veil);
            let alpha = smooth * 0.88;
            draw_rectangle(0.0, 0.0, WIDTH, HEIGHT, Color::new(0.74, 0.78, 0.83, alpha));
        }
    }
    let treatment_using = game.player.inventory.treatment.using;
    if !paused && !bag_open && !show_map && !picking_respawn_overlay && !matches!(game.phase, Phase::Won | Phase::Lost) {
        let mut action_drawn = false;
        if let Some(point) = cursor {
            let player = &game.player;
            let firearm = match player.weapon {
                Some(kind) if kind.magazine_fed() => Some((
                    player.carbine.reload_progress(),
                    player.carbine.spread_angle(),
                    &player.carbine.aim,
                )),
                Some(WeaponKind::Shotgun) => Some((
                    player.shotgun.reload_progress(),
                    player.shotgun.spread_angle(),
                    &player.shotgun.aim,
                )),
                Some(WeaponKind::Crossbow) => Some((
                    player.crossbow.reload_progress(),
                    player.crossbow.spread_angle(),
                    &player.crossbow.aim,
                )),
                _ => None,
            };
            match firearm {
                Some((reload, angle, aim)) => {
                    let color = if aim.raising() {
                        ACCENT_GOLD
                    } else if aim.ready() {
                        TEXT_PRIMARY
                    } else {
                        SEMANTIC_OXYGEN
                    };
                    firearm_crosshair(point);
                    if let Some((_, med, left, total)) = treatment_using {
                        let frac = (1.0 - left as f32 / total.max(1) as f32).clamp(0.0, 1.0);
                        let rem_s = left as f32 / 60.0;
                        reticle_arc(point, frac, SEMANTIC_OK);
                        draw_reticle_action_badge(
                            point,
                            SEMANTIC_OK,
                            ReticleActionIcon::Med(med),
                            game.time,
                            Some(rem_s),
                            false,
                        );
                        action_drawn = true;
                    } else if let Some(progress) = reload {
                        reticle_arc(point, progress, ACCENT_GOLD);
                        draw_reticle_action_badge(
                            point,
                            ACCENT_GOLD,
                            ReticleActionIcon::Reload,
                            game.time,
                            None,
                            false,
                        );
                        action_drawn = true;
                    } else {
                        let center = world_view.screen_at(player.render_grip_origin());
                        let to_mouse = point - center;
                        let distance = to_mouse.length();
                        let direction = world_view.screen_direction(player.aim);
                        let alignment = direction.dot(to_mouse.normalize_or_zero());
                        // Keep a badly lagging arc close to the character until the gun catches up.
                        let blend = ((alignment - 0.42) / (0.97 - 0.42)).clamp(0.0, 1.0);
                        let blend = blend * blend * (3.0 - 2.0 * blend);
                        let close_radius = distance.min(27.0);
                        let radius = close_radius + (distance - close_radius) * blend;
                        spread_arc(center, direction * radius, angle, color);
                    }
                }
                None => {
                    crosshair(point);
                    if let Some((_, med, left, total)) = treatment_using {
                        let frac = (1.0 - left as f32 / total.max(1) as f32).clamp(0.0, 1.0);
                        let rem_s = left as f32 / 60.0;
                        reticle_arc(point, frac, SEMANTIC_OK);
                        draw_reticle_action_badge(
                            point,
                            SEMANTIC_OK,
                            ReticleActionIcon::Med(med),
                            game.time,
                            Some(rem_s),
                            false,
                        );
                        action_drawn = true;
                    } else if let Some((gkind, _)) = player.active_throwable() {
                        if player.grenade_hand.pulling_pin {
                            let frac = (player.grenade_hand.pin_progress
                                / crate::balance::combat_balance().pin_pull_time)
                                .clamp(0.0, 1.0);
                            reticle_arc(point, frac, ACCENT_GOLD);
                            draw_reticle_action_badge(
                                point,
                                ACCENT_GOLD,
                                ReticleActionIcon::Grenade(gkind),
                                game.time,
                                None,
                                false,
                            );
                            action_drawn = true;
                        } else if player.grenade_hand.pin_pulled {
                            let frac = 1.0 - player.grenade_hand.cook_fraction(gkind);
                            let cook_color = if player.grenade_hand.fuse_remaining < 0.85
                                && ((game.time * 14.0) as u32).is_multiple_of(2)
                            {
                                SEMANTIC_DANGER
                            } else {
                                ACCENT_GOLD
                            };
                            reticle_arc(point, frac, cook_color);
                            draw_reticle_action_badge(
                                point,
                                cook_color,
                                ReticleActionIcon::Grenade(gkind),
                                game.time,
                                Some(player.grenade_hand.fuse_remaining.max(0.0)),
                                true,
                            );
                            action_drawn = true;
                        }
                    }
                }
            }
            if let Some(marker) = game.hit_marker {
                draw_hit_marker(point, marker);
            }
            if game.dev_overlay.show_crosshair_distance {
                let origin = if game.has_live_player() {
                    Some(game.player.pos)
                } else {
                    game.battle
                        .as_ref()
                        .and_then(|b| b.observed().map(|(_, f)| f.pos))
                };
                if let Some(origin) = origin {
                    let dist = origin.distance(world_view.world_at(point));
                    let text = format!("{dist:.0}px");
                    let tx = (point.x + 10.0)
                        .min(WIDTH - width(&text, 0.9) - 4.0)
                        .max(2.0);
                    let ty = (point.y + 8.0).min(HEIGHT - 12.0).max(2.0);
                    outlined_label(&text, tx, ty, 0.9, TEXT_PRIMARY);
                }
            }
        }
        // Fallback when cursor is None while channeling a medical item.
        if !action_drawn
            && let Some((_, med, left, total)) = treatment_using
        {
            let anchor = pointer.clamp(vec2(14.0, 14.0), vec2(WIDTH - 14.0, HEIGHT - 14.0));
            let frac = (1.0 - left as f32 / total.max(1) as f32).clamp(0.0, 1.0);
            reticle_arc(anchor, frac, SEMANTIC_OK);
            draw_reticle_action_badge(
                anchor,
                SEMANTIC_OK,
                ReticleActionIcon::Med(med),
                game.time,
                Some(left as f32 / 60.0),
                false,
            );
        }
    }
    let shatter_flash = update_and_draw_damage_feedback(
        game,
        world_view,
        paused || picking_respawn_overlay || matches!(game.phase, Phase::Won | Phase::Lost),
    );
    // Out-of-zone storm edge vignette rendered BEFORE HUD so it never dims minimap or ALIVE counter.
    if !paused
        && !matches!(game.phase, Phase::Won | Phase::Lost)
        && !show_map
        && !bag_open
        && let Some(b) = &game.battle
        && let Some(surv) = &b.survival
    {
        let z = surv.zone(b.time);
        let subj = game.camera_subject();
        if subj.distance(z.center) > z.radius {
            let pulse = 0.5 + 0.5 * (game.time * 4.0).sin();
            draw_soft_edge_vignette(
                18.0,
                Color::new(0.84, 0.24, 0.18, 0.20 + 0.08 * pulse),
            );
        }
    }
    if game.has_live_player() && !bag_open && !show_map {
        hud(game, weapons, language, shatter_flash);
        fleet::prompt(game,language,&keybinds.get(BindAction::Interact).label(language));
    }
    if !paused && !matches!(game.phase, Phase::Won | Phase::Lost) && !show_map && !bag_open {
        if let Some(b) = &game.battle {
            air::notice(b,language);
            atlas::marks(b, Vec2::ZERO, 0., Some(world_view));
            if let Some(t) = b.interact_door(game.player.pos) {
                let dtxt = format!(
                    "[{}] {}",
                    keybinds.get(BindAction::Interact).label(language),
                    if b.board.wall(t) {
                        language.text("Open Door", "开门")
                    } else {
                        language.text("Close Door", "关门")
                    }
                );
                let dw = width(&dtxt, 0.80);
                let pill = Rect::new((240. - dw * 0.5 - 5.).round(), 172., (dw + 10.).round(), 14.);
                draw_rectangle(pill.x, pill.y, pill.w, pill.h, color_u8!(13, 17, 23, 188));
                draw_hairline_rect(pill, BORDER_SUBTLE);
                label(&dtxt, (240. - dw * 0.5).round(), 175., 0.80, ACCENT_GOLD);
            }
            if (!b.aboard(game.player.pos) && b.board.deep(game.player.pos)) || game.player.oxygen < 1. {
                let o = game.player.oxygen;
                if game.player.diving {
                    // Subtle underwater aqua edge tint + low-oxygen pulsing red edge vignette.
                    draw_rectangle(0., 0., WIDTH, HEIGHT, Color::new(0.06, 0.30, 0.42, 0.14));
                    if o < 0.30 {
                        let pulse = 0.5 + 0.5 * (game.time * 9.0).sin();
                        let red = Color::new(0.85, 0.12, 0.14, (0.14 + 0.16 * pulse) * (1.0 - o / 0.30));
                        draw_rectangle_lines(0., 0., WIDTH, HEIGHT, 12., red);
                    }
                }
                if o <= 0.0 {
                    let key = keybinds.get(BindAction::Dive).label(language);
                    let msg = format!("[{key}] {}", language.text("DROWNING", "溺水"));
                    let mw = width(&msg, 0.72);
                    let pill = Rect::new((240. - mw * 0.5 - 5.).round(), 184., (mw + 10.).round(), 13.);
                    draw_rectangle(pill.x, pill.y, pill.w, pill.h, color_u8!(13, 17, 23, 200));
                    draw_hairline_rect(pill, SEMANTIC_DANGER);
                    label(&msg, (240. - mw * 0.5).round(), 187., 0.72, SEMANTIC_DANGER);
                }
            }
        }
        draw_sound_prints(game, world_view);
        if let Some(banner) = game.kill_banner {
            draw_kill_banner(banner, game.battle.as_deref(), language);
        }
    }
    // Draw before the sandbox HUD takes its own navigation path.
    if !paused
        && !show_map
        && matches!(game.phase, Phase::Fighting)
        && let Some(b) = &game.battle
        && game.has_live_player()
    {
        let treatment = &game.player.inventory.treatment;
        if treatment.using.is_none()
            && b.human()
                .is_some_and(|f| f.hp > 0. && f.hp < crate::editor::combat::max_hp() * 0.7)
            && game
                .player
                .inventory
                .items
                .iter()
                .any(|e| matches!(e.kind, crate::inventory::InvItemKind::Med(_, 1..)))
        {
            label_shadow("H  +", 230., 152., 0.8, GOLD);
        }
        if let Some((_, m, left, total)) = treatment.using {
            let p = 1. - left as f32 / total.max(1) as f32;
            let at = (cursor.unwrap_or(vec2(WIDTH, HEIGHT) * 0.5) + vec2(0., 18.))
                .clamp(vec2(48., 8.), vec2(WIDTH - 48., HEIGHT - 16.));
            crate::inventory_ui::medical_icon(at - Vec2::X * 42., m);
            label_shadow(
                &format!("{}  {:.1}s", m.localized(language), left as f32 / 60.),
                at.x - 33.,
                at.y - 2.,
                0.8,
                IVORY,
            );
            draw_rectangle(at.x - 40., at.y + 9., 80., 3., INK);
            draw_rectangle(at.x - 40., at.y + 9., 80. * p, 3., AQUA);
        }
        if treatment.boost > 0 {
            let energy = treatment.boost as f32
                / (60. * crate::balance::combat_balance().drink_duration).max(1.);
            draw_rectangle(200., 168., 80., 2., INK);
            draw_rectangle(200., 168., 80. * energy.min(1.), 2., GOLD);
            label_shadow(
                &format!(
                    "{} {}s",
                    language.text("Healing", "恢复中"),
                    treatment.boost.div_ceil(60)
                ),
                208.,
                172.,
                0.7,
                AQUA,
            );
        }
    }
    if let Some(d) = game.drill() {
        if !paused {
            facility::hud(game, d, pointer, show_map, world_view, language);
            if show_map && d.room == 0 {
                draw_training_skin_picker(game.player_skin, pointer, language);
            }
        }
        return;
    }
    if let Some(b) = &game.battle {
        if !paused {
            let respawn_rem = b.human_respawn_remaining();
            let draw_mini = !show_map
                && !bag_open
                && !matches!(game.phase, Phase::Won | Phase::Lost)
                && respawn_rem.is_none();
            if draw_mini
                && let Map::Skirmish(setup) = game.map
            {
                draw_minimap(
                    game,
                    b,
                    setup,
                    free_cam,
                    minimap_cache,
                    language,
                );
            }

            let score_x = 1.0;
            let mut score_top = if draw_mini { 66.0 } else { 4.0 };
            if draw_mini && b.survival.is_some() {
                survival::zone_bar(b, game.camera_subject(), Rect::new(1.0, 66.0, 64.0, 16.0), language);
                score_top = 84.0;
            }
            if !show_map
                && !bag_open
                && respawn_rem.is_none()
                && !matches!(game.phase, Phase::Won | Phase::Lost)
            {
                let mut kb_top = score_top;
                if b.rules.play_mode == PlayMode::ControlPoint {
                    let target = combat_balance().cp_target_score.max(1.0);
                    let s0 = b.team_scores[0];
                    let s1 = b.team_scores[1];
                    let t1c = crate::editor::team_color(0);
                    let t2c = crate::editor::team_color(1);
                    let has_gold = matches!(game.map, Map::Skirmish(s) if s.human().is_some());
                    let box_h = (20.0_f32 + b.zones.len() as f32 * 9.0 + if has_gold { 10.0 } else { 2.0 })
                        .min((170.0_f32 - score_top).max(20.0));
                    let cp_card = Rect::new(score_x, score_top, 136.0, box_h);
                    let ink = color_u8!(22, 28, 36, 245);
                    let amber = color_u8!(176, 114, 14, 250);
                    draw_flat_panel(cp_card, color_u8!(238, 243, 248, 168), color_u8!(38, 48, 60, 140));
                    let head0 = format!("{}1 {:.0}/{:.0}", language.text("T", "阵营"), s0, target);
                    let head1 = format!("{}2 {:.0}/{:.0}", language.text("T", "阵营"), s1, target);
                    label(&head0, score_x + 3.0, score_top + 1.5, 0.72, ink);
                    label(&head1, score_x + 70.0, score_top + 1.5, 0.72, ink);
                    rect(score_x + 3.0, score_top + 10.5, 60.0, 2.5, color_u8!(48, 60, 74, 110));
                    rect(score_x + 3.0, score_top + 10.5, 60.0 * (s0 / target).clamp(0., 1.), 2.0, t1c);
                    rect(score_x + 70.0, score_top + 10.5, 60.0, 2.5, color_u8!(48, 60, 74, 110));
                    rect(score_x + 70.0, score_top + 10.5, 60.0 * (s1 / target).clamp(0., 1.), 2.0, t2c);
                    let mut ly = score_top + 15.5;
                    for (idx, z) in b.zones.iter().enumerate() {
                        if ly + 8.0 > cp_card.bottom() - 1.0 {
                            break;
                        }
                        let zc = match z.owner {
                            Some(t) if !z.contested => crate::editor::team_color(t),
                            _ if z.contested => amber,
                            _ => color_u8!(56, 68, 82, 230),
                        };
                        let ztxt = format!(
                            "{}{} {:.0}s  {}:{}",
                            language.text("Z", "区"),
                            idx + 1,
                            z.remaining.ceil(),
                            z.team_counts[0],
                            z.team_counts[1]
                        );
                        label(&ztxt, score_x + 3.0, ly, 0.64, zc);
                        ly += 8.5;
                    }
                    if let Map::Skirmish(s) = game.map
                        && let Some(hi) = s.human()
                        && ly + 7.5 <= cp_card.bottom() - 1.0
                    {
                        let gtxt = format!("{}: {}", language.text("GOLD", "金币"), b.gold[hi]);
                        label(&gtxt, score_x + 3.0, ly, 0.68, amber);
                    }
                    kb_top = (score_top + box_h + 2.5).min(170.0);
                }
                if !b.rules.battle().elimination && kb_top < 162.0 {
                    let _ = draw_compact_team_killboard(b, language, score_x, kb_top, 170.0);
                }
            }

            if matches!(game.phase, Phase::Fighting) && !show_map && !bag_open {
                draw_kill_feed(b, game.map, weapons, language);
                survival::warning_hud(b, world_view, game.time);
            }
            if !game.has_live_player()
                && !bag_open
                && !matches!(game.phase, Phase::Won | Phase::Lost)
                && respawn_rem.is_none()
            {
                draw_rectangle(0., HEIGHT - 20., WIDTH, 20., color_u8!(13, 17, 23, 198));
                draw_rectangle(0., HEIGHT - 20., WIDTH, 1., BORDER_SUBTLE);
                if free_cam {
                    let msg = match language {
                        Language::English => format!(
                            "FREE CAM   WASD Pan   WHEEL Zoom({spec_zoom:.1}x)   SPACE Follow   TAB Lock"
                        ),
                        Language::SimplifiedChinese => format!(
                            "自由视角   WASD移动   滚轮缩放({spec_zoom:.1}x)   SPACE固定视角   TAB锁人"
                        ),
                    };
                    let sc = (440.0 / width(&msg, 1.).max(1.)).clamp(0.45, 0.72);
                    outlined_label(&msg, 6., HEIGHT - 13., sc, AQUA);
                } else if let Some((i, f)) = b.observed() {
                    // Compact observed fighter vitals (armor strip + HP w/ 70% notch + 4-stage boost bar).
                    let vx = 6.0;
                    let vw = 104.0;
                    let vh = 6.0;
                    let vy = HEIGHT - 32.0;
                    draw_rectangle(vx, vy, vw, vh, color_u8!(12, 16, 22, 205));
                    let max_hp = crate::editor::combat::max_hp().max(1.0);
                    let hp_frac = (f.hp / max_hp).clamp(0.0, 1.0);
                    let fw = (vw * hp_frac).round().clamp(0.0, vw);
                    if fw > 0.0 {
                        let col = if hp_frac <= 0.28 {
                            SEMANTIC_DANGER
                        } else {
                            color_u8!(248, 246, 238, 255)
                        };
                        draw_rectangle(vx, vy, fw, vh, col);
                    }
                    let n70 = vx + (vw * crate::inventory::Treatment::HEAL_CAP_RATIO).round();
                    draw_rectangle(n70, vy, 0.75, vh, color_u8!(14, 19, 28, 210));
                    draw_rectangle_lines(vx - 0.5, vy - 0.5, vw + 1.0, vh + 1.0, 0.75, BORDER_SUBTLE);
                    if f.inventory.treatment.boost > 0 {
                        draw_boost_bar(
                            vx,
                            vy + vh + 2.0,
                            vw,
                            2.5,
                            f.inventory.treatment.boost_fraction(),
                            f.inventory.treatment.boost_tier(),
                        );
                    }
                    let who = match language {
                        Language::English => format!(
                            "WATCH {}   TAB Next   SPACE Free Cam",
                            fighter_display_name(b, i, language)
                        ),
                        Language::SimplifiedChinese => format!(
                            "观战 {}   TAB切换   SPACE自由视角",
                            fighter_display_name(b, i, language)
                        ),
                    };
                    let who_scale = (365.0 / width(&who, 1.).max(1.)).clamp(0.50, 0.85);
                    outlined_label(
                        &who,
                        6.,
                        HEIGHT - 14. + (1.0 - who_scale) * 2.0,
                        who_scale,
                        fighter_accent(b, i),
                    );
                    if let Some(SlotItem::Weapon(w)) = f.active_item() {
                        weapons.draw_hud(
                            w,
                            f.loadout.active_attachments(),
                            vec2(WIDTH - 76., HEIGHT - 10.),
                            vec2(32., 13.),
                            1.,
                            INK,
                            IVORY,
                        );
                        if b.server_authoritative {
                            let mut right = WIDTH - 8.;
                            for part in crate::attachments::AttachmentSlot::ALL
                                .into_iter()
                                .rev()
                                .filter_map(|s| f.loadout.active_attachments().get(s))
                            {
                                let text = part.short_name(language);
                                right -= width(text, 0.62);
                                outlined_label(text, right, HEIGHT - 28., 0.62, part.accent_color());
                                right -= 5.;
                            }
                        }
                    }
                    if matches!(f.active_item(), Some(SlotItem::Weapon(_))) && let Some((n, cap)) = f.ammo() {
                        outlined_label(&format!("{n}/{cap}"), WIDTH - 54., HEIGHT - 15., 1., IVORY);
                    }
                }
            }
            if matches!(game.phase, Phase::Won | Phase::Lost) {
                match_result(b, weapons, language, pointer, result_ui);
            } else if let Map::Skirmish(setup) = game.map {
                if let Some(rem) = respawn_rem
                    && !show_map
                {
                    draw_respawn_overlay(
                        game,
                        b,
                        rem,
                        weapons,
                        language,
                        pointer,
                        game.time,
                        minimap_cache,
                    );
                }
                if !show_map
                    && !bag_open
                    && !free_cam
                    && respawn_rem.is_none()
                    && b.rules.play_mode != PlayMode::Legacy
                {
                    draw_team_pings_hud(game, b, setup, world_view, language);
                    draw_ping_notifications(game, b, setup, language);
                }
                if ping_wheel.open && !show_map && !bag_open && respawn_rem.is_none() {
                    draw_ping_wheel(ping_wheel, pointer, language);
                }
                if show_map {
                    mark_tip_seen(1 << 3);
                    deployment_map(game, b, setup, language, free_cam, minimap_cache, pointer);
                } else if !bag_open && respawn_rem.is_none() && game.has_live_player() {
                    update_and_draw_contextual_tips(
                        game,
                        b,
                        language,
                        &map_key_label,
                        keybinds.get(BindAction::Dive).label(language),
                    );
                }
            }
            if !bag_open
                && !matches!(game.phase, Phase::Won | Phase::Lost)
                && respawn_rem.is_none()
            {
                let (ax, ay) = if show_map { (6.0, 4.0) } else { (68.0, 1.0) };
                draw_alive_kills_boxes(game, b, language, ax, ay, map_open || show_map, true, 14.0);
            }
        }
        return;
    }
    if !paused {
        if game.map == Map::Training {
            draw_training_skin_picker(game.player_skin, pointer, language);
        }
        match game.phase {
            Phase::Incoming => {
                let title = match language {
                    Language::English => format!("WAVE {} INCOMING", game.wave),
                    Language::SimplifiedChinese => format!("第 {} 波敌人来袭", game.wave),
                };
                rect(176.0, 65.0, 128.0, 16.0, PANEL);
                rect(
                    176.0,
                    80.0,
                    128.0 * (game.countdown / if game.wave == 1 { 1.5 } else { 2.3 }),
                    1.0,
                    GOLD,
                );
                center_label(&title, 70.0, 1.0, GOLD);
            }
            Phase::Won => overlay(
                language.text("LANTERN LIT", "提灯长明"),
                language.text("ALL WAVES CLEARED", "已击退所有敌人"),
                language.text("ENTER TO PLAY AGAIN", "按回车再玩一局"),
                AQUA,
            ),
            Phase::Lost => overlay(
                language.text("LIGHTS OUT", "提灯熄灭"),
                language.text("THE HOLLOW TOOK YOUR LIGHT", "你倒在了遗迹中"),
                language.text("ENTER TO TRY AGAIN", "按回车再试一次"),
                CORAL,
            ),
            Phase::Fighting => {}
        }
    }
}

pub fn training_skin_picker_rects() -> (Rect, Rect, Rect) {
    let panel = Rect::new(362.0, 240.0, 108.0, 20.0);
    let prev = Rect::new(panel.x + 2.0, panel.y + 2.0, 16.0, 16.0);
    let next = Rect::new(panel.right() - 18.0, panel.y + 2.0, 16.0, 16.0);
    (panel, prev, next)
}

fn draw_training_skin_picker(
    skin: crate::hero::HeroSkin,
    pointer: Vec2,
    language: Language,
) {
    let (panel, prev, next) = training_skin_picker_rects();
    draw_flat_panel(
        panel,
        SURFACE_1,
        if panel.contains(pointer) {
            BORDER_ACTIVE
        } else {
            BORDER_SUBTLE
        },
    );

    for (btn, glyph) in [(prev, "<"), (next, ">")] {
        let hover = btn.contains(pointer);
        draw_flat_panel(
            btn,
            if hover { SURFACE_HOVER } else { SURFACE_2 },
            if hover { ACCENT_GOLD } else { BORDER_SUBTLE },
        );
        let gw = width(glyph, 0.72);
        let gh = crate::pixel_text::height(glyph, 0.72);
        label(
            glyph,
            (btn.x + (btn.w - gw) * 0.5).round(),
            (btn.y + (btn.h - gh) * 0.5).round(),
            0.72,
            if hover { ACCENT_GOLD } else { TEXT_PRIMARY },
        );
    }

    let title = format!(
        "{} ({}/{})",
        skin.label(language),
        skin.index() + 1,
        crate::hero::HeroSkin::ALL.len()
    );
    let inner_w = panel.w - 42.0;
    let sc = (inner_w / width(&title, 1.0).max(1.0)).clamp(0.42, 0.62);
    let tw = width(&title, sc);
    let th = crate::pixel_text::height(&title, sc);
    label(
        &title,
        (panel.x + 21.0 + (inner_w - tw) * 0.5).round(),
        (panel.y + (panel.h - th) * 0.5).round(),
        sc,
        GOLD,
    );
}

fn aim_triangle(feet: Vec2, aim: Vec2, color: Color) {
    let edge = (aim / AIM_RING).length().recip();
    let base = feet + aim * (edge - 1.0);
    let side = vec2(-aim.y, aim.x);
    draw_triangle(
        (base + aim * 7.0).round(),
        (base + side * 4.0).round(),
        (base - side * 4.0).round(),
        INK,
    );
    let inner = base + aim;
    draw_triangle(
        (base + aim * 5.0).round(),
        (inner + side * 2.5).round(),
        (inner - side * 2.5).round(),
        color,
    );
}

fn chamber(time: f32) {
    rect(12.0, 47.0, 456.0, 191.0, EDGE);
    rect(13.0, 48.0, 454.0, 189.0, color_u8!(16, 22, 34, 255));
    rect(20.0, 53.0, 440.0, 177.0, color_u8!(45, 58, 71, 255));
    rect(23.0, 56.0, 434.0, 170.0, color_u8!(10, 19, 27, 255));

    for row in 0..12 {
        for col in 0..36 {
            let x = 24.0 + col as f32 * 12.0;
            let y = 57.0 + row as f32 * 14.0;
            let seed = col * 29 + row * 73 + col * row * 13;
            let base = 30 + (seed % 5) as u8 * 2;
            rect(
                x,
                y,
                12.0,
                14.0,
                Color::from_rgba(base - 4, base + 11, base + 20, 255),
            );
            rect(x, y + 13.0, 12.0, 1.0, color_u8!(21, 33, 45, 255));
            rect(
                x + if row % 2 == 0 { 0.0 } else { 6.0 },
                y,
                1.0,
                13.0,
                color_u8!(23, 36, 47, 255),
            );
            if seed % 9 == 0 {
                rect(x + 2.0, y + 3.0, 3.0, 1.0, color_u8!(57, 74, 82, 255));
                rect(x + 4.0, y + 4.0, 2.0, 1.0, color_u8!(23, 38, 50, 255));
            }
            if seed % 17 == 0 {
                rect(x + 8.0, y + 9.0, 2.0, 1.0, color_u8!(77, 88, 88, 255));
            }
        }
    }

    let stone = color_u8!(55, 72, 83, 255);
    for x in (24..456).step_by(12) {
        rect(x as f32, 53.0, 10.0, 2.0, stone);
        rect(x as f32, 226.0, 10.0, 2.0, stone);
    }
    for y in (57..225).step_by(14) {
        rect(20.0, y as f32, 2.0, 12.0, stone);
        rect(458.0, y as f32, 2.0, 12.0, stone);
    }
    rect(24.0, 57.0, 432.0, 7.0, color_u8!(9, 17, 26, 90));
    rect(24.0, 217.0, 432.0, 8.0, color_u8!(9, 17, 26, 57));

    floor_seal();
    for (x, y) in [(37.0, 67.0), (443.0, 67.0), (37.0, 215.0), (443.0, 215.0)] {
        brazier(x, y, time);
    }

    rect(223.0, 51.0, 34.0, 13.0, INK);
    rect(225.0, 49.0, 30.0, 2.0, stone);
    rect(227.0, 54.0, 26.0, 9.0, PANEL);
    rect(229.0, 62.0, 22.0, 2.0, EDGE);
    for x in [231.0, 237.0, 242.0, 248.0] {
        rect(x, 53.0, 1.0, 10.0, stone);
    }
    diamond(240.0, 57.0, 2, GOLD);
}

fn tiled_floor(floor: Rect, visible: Rect) {
    rect(
        floor.x - 4.0,
        floor.y - 4.0,
        floor.w + 8.0,
        floor.h + 8.0,
        EDGE,
    );
    rect(
        floor.x - 2.0,
        floor.y - 2.0,
        floor.w + 4.0,
        floor.h + 4.0,
        INK,
    );
    rect(
        floor.x,
        floor.y,
        floor.w,
        floor.h,
        color_u8!(30, 48, 55, 255),
    );

    let row_start = ((visible.y - floor.y) / 14.0).floor().max(0.0) as usize;
    let row_end = ((visible.bottom() - floor.y) / 14.0)
        .ceil()
        .min((floor.h / 14.0).floor()) as usize;
    let column_start = ((visible.x - floor.x - 8.0) / 16.0).floor().max(0.0) as usize;
    let column_end = ((visible.right() - floor.x) / 16.0)
        .ceil()
        .min((floor.w / 16.0).floor()) as usize;
    let left = visible.x.max(floor.x);
    let right = visible.right().min(floor.right());
    for row in row_start..row_end {
        let y = floor.y + row as f32 * 14.0;
        rect(left, y, right - left, 1.0, color_u8!(23, 37, 45, 255));
        for column in column_start..column_end {
            let x = floor.x + column as f32 * 16.0 + (row % 2) as f32 * 8.0;
            rect(x, y + 1.0, 1.0, 13.0, color_u8!(23, 37, 45, 255));
            if (row * 7 + column * 3) % 13 == 0 {
                rect(x + 4.0, y + 5.0, 3.0, 1.0, color_u8!(51, 68, 70, 255));
            }
        }
    }
}

fn match_floor(
    visible: Rect,
    board: &crate::editor::board::Board,
    setup: &crate::editor::Setup,
    fog: Option<&crate::editor::fog::FogOfWar>,
    language: Language,
    battle: Option<&Battle>,
) {
    use crate::editor::board::*;
    let world_size = board.size();
    let board_side = board.side() as i32;
    tiled_floor(Rect::new(0., 0., world_size, world_size), visible);
    for offset in (0..world_size as i32).step_by(32) {
        let d = offset as f32;
        for (x, y, w, h) in [
            (d, 0., 22., 2.),
            (d, world_size - 2., 22., 2.),
            (0., d, 2., 22.),
            (world_size - 2., d, 2., 22.),
        ] {
            rect(x, y, w, h, EDGE);
        }
    }
    let first = cell(visible.point()).max(IVec2::ZERO);
    let last = cell(visible.point() + visible.size()).min(IVec2::splat(board_side - 1));
    for y in first.y..=last.y {
        for x in first.x..=last.x {
            let tile = ivec2(x, y);
            let kind = board.cell_kind(tile);
            let base = tile.as_vec2() * TILE;
            let scorched = battle.is_some_and(|b| b.is_scorched(tile));
            if matches!(board_side, 193 | 255 | 384) {
                valley::ground_scorched(board, tile, scorched);
                continue;
            }
            if kind == CellKind::Floor && scorched {
                draw_rectangle(base.x, base.y, TILE, TILE, Color::new(0.08, 0.06, 0.06, 0.42));
            }
            if kind == CellKind::Void {
                rect(base.x, base.y, TILE, TILE, FOG_UNEXPLORED);
                if board.cell_kind(tile - IVec2::Y) == CellKind::Floor {
                    rect(base.x, base.y, TILE, 2., EDGE);
                }
                if board.cell_kind(tile - IVec2::X) == CellKind::Floor {
                    rect(base.x, base.y, 2., TILE, EDGE);
                }
                continue;
            }
            if kind != CellKind::Floor {
                continue;
            }
            let pattern =
                (u64::from(x as u32) * 17 + u64::from(y as u32) * 43 + setup.seed % 97) % 53;
            if pattern == 0 {
                rect(
                    base.x + 4.,
                    base.y + 12.,
                    23.,
                    7.,
                    color_u8!(21, 36, 42, 255),
                );
                for k in 0..7 {
                    rect(
                        base.x + 6. + 3. * k as f32,
                        base.y + 13.,
                        1.,
                        4.,
                        color_u8!(63, 80, 82, 255),
                    );
                }
            } else if pattern == 1 || pattern == 7 {
                for k in 0..3 {
                    rect(
                        base.x + 5. + k as f32 * 7.,
                        base.y + 23.,
                        4.,
                        1.,
                        color_u8!(84, 88, 76, 255),
                    );
                }
            }
        }
    }
    if board.survey().is_some() { valley::details(board,first,last); }
    // Online spawn choices are shared, not permanent per-player locations.
    // Draw them on the deployment map only, independent of live fighter visibility.
    if battle.is_some_and(|b| b.server_authoritative) {
        return;
    }
    for (i, slot) in setup.slots.iter().enumerate() {
        if slot.role == crate::editor::combat::Role::Empty {
            continue;
        }
        if fog.is_some_and(|f| f.tile_state(slot.tile) == crate::editor::fog::Visibility::Unexplored)
        {
            continue;
        }
        let p = center(slot.tile);
        let accent = crate::editor::ACCENTS[i];
        let paint = Color { a: 0.52, ..accent };
        for (dx, dy) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
            let c = p + vec2(dx, dy) * 12.;
            draw_line(c.x, c.y, c.x - dx * 6., c.y, 1.5, paint);
            draw_line(c.x, c.y, c.x, c.y - dy * 6., 1.5, paint);
        }
        let tag = slot_display_name(&setup.slots, i, language);
        let tag_scale = (68.0 / width(&tag, 1.).max(1.)).clamp(0.45, 0.68);
        let tw = width(&tag, tag_scale);
        let th = crate::pixel_text::height(&tag, tag_scale).max(5.0);
        let bw = (tw + 6.0).ceil();
        let bx = (p.x - bw * 0.5).round();
        rect(bx, p.y + 9., bw, 10., color_u8!(30, 45, 51, 255));
        rect(bx, p.y + 9., 2., 10., paint);
        label(
            &tag,
            (bx + 3.0 + (bw - 4.0 - tw) * 0.5).round(),
            (p.y + 9.0 + (10.0 - th) * 0.5).round(),
            tag_scale,
            accent,
        );
    }
}

fn barricade(
    tile: IVec2,
    kind: crate::editor::board::CellKind,
    hp: u16,
    seed: u64,
    time: f32,
) {
    use crate::editor::board::{CellKind, TILE};
    let base = tile.as_vec2() * TILE;
    let Vec2 { x, y } = base;
    let w = TILE;
    let rise = kind.visual_rise();
    rect(x + 2., y + 2., w + 2., w + 1., color_u8!(10, 18, 25, 155));

    match kind {
        CellKind::Boundary => {
            let top = y - rise;
            rect(x, top, w, w + rise, INK);
            rect(x + 1., top + 1., w - 2., w - 2., color_u8!(68, 84, 96, 255));
            rect(x + 4., top + 4., w - 8., w - 8., color_u8!(48, 63, 75, 255));
            rect(x + 1., y + w - rise, w - 2., rise - 1., color_u8!(37, 49, 59, 255));
            rect(x + 1., y + w - rise, w - 2., 1.5, color_u8!(145, 162, 170, 255));
            for dx in [4., w - 6.] {
                rect(x + dx, top + 3., 2., 2., MUTED);
            }
            return;
        }
        CellKind::StoneLow => {
            let top = y - rise;
            rect(x + 1., top + 1., w - 2., w + rise - 2., INK);
            rect(
                x + 2.,
                top + 2.,
                w - 4.,
                w - 6.,
                color_u8!(108, 123, 126, 255),
            );
            rect(
                x + 4.,
                top + 4.,
                w - 8.,
                w - 10.,
                color_u8!(82, 97, 102, 255),
            );
            rect(x + 2., y + w - rise - 2., w - 4., rise + 1., EDGE);
            rect(x + 2., y + w - rise - 2., w - 4., 1.5, IVORY);
            for d in [4., 12., 20.] {
                rect(x + d, y + w - rise, 4., 2., GOLD);
            }
            return;
        }
        CellKind::WoodLow => {
            let top = y - rise;
            rect(x + 1., top + 1., w - 2., w + rise - 2., INK);
            rect(
                x + 2.,
                top + 2.,
                w - 4.,
                w - 6.,
                color_u8!(168, 118, 68, 255),
            );
            for i in 1..4 {
                rect(
                    x + 2.,
                    top + 2. + 6. * i as f32,
                    w - 4.,
                    1.,
                    color_u8!(102, 68, 38, 255),
                );
            }
            draw_line(
                x + 5.,
                top + w - 7.,
                x + w - 6.,
                top + 5.,
                3.,
                color_u8!(194, 142, 86, 255),
            );
            rect(
                x + 2.,
                y + w - rise - 2.,
                w - 4.,
                rise + 1.,
                color_u8!(94, 62, 34, 255),
            );
            draw_wood_damage(x, top, w, hp, kind.max_hp());
            return;
        }
        CellKind::WoodHigh => {
            let top = y - rise;
            rect(x, top, w, w + rise, INK);
            rect(
                x + 1.,
                top + 1.,
                w - 2.,
                w - 2.,
                color_u8!(118, 81, 49, 255),
            );
            for i in 1..4 {
                rect(
                    x + 1.,
                    top + 7. * i as f32,
                    w - 2.,
                    1.,
                    color_u8!(72, 50, 32, 255),
                );
            }
            draw_line(
                x + 4.,
                top + w - 5.,
                x + w - 5.,
                top + 4.,
                4.,
                color_u8!(152, 108, 66, 255),
            );
            rect(
                x + 1.,
                y + w - rise,
                w - 2.,
                rise - 1.,
                color_u8!(74, 52, 34, 255),
            );
            for dx in [2., w - 5.] {
                rect(x + dx, top + 1., 3., w + rise - 3., color_u8!(71, 77, 75, 255));
                for dy in [3., w - 4.] {
                    rect(x + dx + 1., top + dy, 1., 1., MUTED);
                }
            }
            draw_wood_damage(x, top, w, hp, kind.max_hp());
            return;
        }
        _ => {}
    }

    let section = ((tile.x / 3) as u64 * 11 + (tile.y / 3) as u64 * 17 + seed % 13) % 7;
    let variant = (tile.x * 7 + tile.y * 11 + (seed % 31) as i32).rem_euclid(5);
    if section == 4 && variant < 3 {
        let top = y - 7.;
        rect(x, top, w, w + 7., INK);
        rect(x + 1., top + 1., w - 2., w - 2., color_u8!(77, 95, 91, 255));
        rect(x + 1., y + w - 7., w - 2., 6., color_u8!(48, 61, 65, 255));
        let center = vec2(x + 16., top + 15.);
        draw_poly(
            center.x,
            center.y,
            8,
            12.,
            22.5,
            color_u8!(109, 125, 115, 255),
        );
        draw_poly(center.x, center.y, 8, 10., 22.5, INK);
        for blade in 0..4 {
            let angle = time * 2.4 + variant as f32 + blade as f32 * std::f32::consts::FRAC_PI_2;
            let arm = Vec2::from_angle(angle);
            draw_triangle(
                center,
                center + arm * 8.,
                center + arm * 5. + arm.perp() * 5.,
                color_u8!(78, 98, 96, 255),
            );
        }
        rect(center.x - 2., center.y - 2., 4., 4., MUTED);
        for offset in [-6., 0., 6.] {
            rect(
                center.x - 9.,
                center.y + offset,
                18.,
                1.,
                color_u8!(52, 71, 73, 255),
            );
        }
        rect(x + 4., y + w - 5., 4., 2., color_u8!(121, 159, 130, 255));
        return;
    }
    if section == 3 {
        let top = y - 6.;
        rect(x, top, w, w + 6., INK);
        rect(
            x + 1.,
            top + 1.,
            w - 2.,
            w - 2.,
            color_u8!(98, 107, 100, 255),
        );
        rect(x + 1., y + w - 6., w - 2., 5., color_u8!(61, 71, 69, 255));
        for dx in [3., w - 8.] {
            rect(x + dx, top + 4., 5., 2., color_u8!(62, 71, 68, 255));
            rect(x + dx, top + w - 7., 5., 2., color_u8!(62, 71, 68, 255));
        }
        rect(x + 4., top + 13., w - 8., 6., color_u8!(60, 68, 66, 255));
        for i in 0..3 {
            let dx = x + 7. + i as f32 * 7.;
            draw_line(
                dx,
                top + 17.,
                dx + 3.,
                top + 14.,
                2.,
                color_u8!(178, 155, 98, 255),
            );
        }
        return;
    }
    rect(x, y - rise, w, w + rise, INK);
    rect(
        x + 1.,
        y - rise + 1.,
        w - 2.,
        w - 2.,
        color_u8!(78, 96, 102, 255),
    );
    rect(
        x + 3.,
        y - rise + 3.,
        w - 6.,
        w - 6.,
        color_u8!(55, 72, 80, 255),
    );
    let front = y + w - rise;
    rect(x + 1., front, w - 2., rise - 1., EDGE);
    rect(x + 1., front, w - 2., 1., MUTED);
    for dx in [4., w - 6.] {
        rect(
            x + dx,
            y - rise + 2.,
            2.,
            w - 4.,
            color_u8!(98, 115, 116, 255),
        );
        rect(
            x + dx,
            front + 2.,
            2.,
            rise - 4.,
            color_u8!(71, 86, 94, 255),
        );
    }
    if (tile.x * 3 + tile.y * 7) % 5 == 0 {
        for d in [0., 5., 10.] {
            draw_line(x + 9. + d, front + 6., x + 12. + d, front + 2., 2., GOLD);
        }
    } else {
        for dy in [0., 3., 6.] {
            rect(x + 11., y + 2. + dy, 10., 1., EDGE);
        }
    }
}

fn draw_wood_damage(x: f32, top: f32, w: f32, hp: u16, max_hp: u16) {
    if max_hp == 0 || hp >= max_hp {
        return;
    }
    let ratio = f32::from(hp) / f32::from(max_hp);
    // Pixel-snapped notch cracks and light wood splinters instead of smooth vector lines.
    for (dx, dy) in [(6., 8.), (8., 9.), (10., 11.), (12., 12.)] {
        rect(x + dx, top + dy, 2., 2., INK);
        rect(x + dx, top + dy + 2., 1., 1., color_u8!(214, 174, 114, 220));
    }
    if ratio < 0.65 {
        for (dx, dy) in [(16., 11.), (18., 9.), (21., 8.), (23., 9.)] {
            rect(x + dx, top + dy, 2., 2., INK);
        }
    }
    if ratio < 0.35 {
        for (dx, dy) in [(11., 15.), (14., 17.), (17., 19.), (20., 21.)] {
            rect(x + dx, top + dy, 2., 2., INK);
            rect(x + dx + 2., top + dy, 1., 1., color_u8!(228, 192, 132, 230));
        }
    }
    let bar_w = w - 8.;
    rect(x + 4., top + 2., bar_w, 3., INK);
    rect(
        x + 5.,
        top + 3.,
        ((bar_w - 2.) * ratio).max(1.),
        1.,
        if ratio > 0.5 { GOLD } else { CORAL },
    );
}

fn training_chamber(
    range: &TrainingRange,
    gear: &GearSprites,
    visible: Rect,
    language: Language,
) {
    let floor = crate::arena::TRAINING_FLOOR;
    tiled_floor(floor, visible);
    let lane = color_u8!(70, 95, 92, 255);
    rect(floor.x, floor.y, floor.w, 9.0, INK);
    for x in (12..474).step_by(12) {
        rect(x as f32, floor.y + 1.0, 9.0, 5.0, EDGE);
    }
    rect(12.0, floor.y + 7.0, 456.0, 1.0, MUTED);
    for x in LANE_EDGES {
        for y in ((floor.y as i32 + 14)..TRAINING_LINE_Y as i32).step_by(12) {
            rect(x, y as f32, 1.0, 6.0, lane);
        }
    }
    for distance in TARGET_DISTANCES {
        let y = TRAINING_LINE_Y - f32::from(distance);
        rect(12.0, y + 2.0, 455.0, 1.0, lane);
        let distance = distance.to_string();
        rect(9.0, y - 9.0, 22.0, 11.0, INK);
        label(
            &distance,
            20.0 - width(&distance, 1.0) * 0.5,
            y - 7.0,
            1.0,
            IVORY,
        );
    }
    rect(12.0, TRAINING_LINE_Y, 456.0, 4.0, PANEL);
    for x in (14..466).step_by(10) {
        rect(x as f32, TRAINING_LINE_Y + 1.0, 5.0, 2.0, GOLD);
    }
    let fixed = language.text("FIXED TARGETS", "固定靶");
    let moving = language.text("MOVING TARGETS", "移动靶");
    label(
        fixed,
        147.0 - width(fixed, 1.0) * 0.5,
        TRAINING_LINE_Y - 14.0,
        1.0,
        IVORY,
    );
    label(
        moving,
        349.0 - width(moving, 1.0) * 0.5,
        TRAINING_LINE_Y - 14.0,
        1.0,
        AQUA,
    );
    rect(12.0, TRAINING_BENCH_Y - 20.0, 456.0, 1.0, lane);
    for (start, end) in range.targets.iter().filter_map(TrainingTarget::track) {
        let track = color_u8!(56, 96, 109, 255);
        rect(
            start.x - 5.0,
            start.y - 2.0,
            end.x - start.x + 10.0,
            6.0,
            INK,
        );
        rect(
            start.x - 3.0,
            start.y - 1.0,
            end.x - start.x + 6.0,
            3.0,
            track,
        );
        for x in (start.x as i32..=end.x as i32).step_by(7) {
            rect(x as f32, start.y - 2.0, 1.0, 5.0, EDGE);
        }
    }
    draw_armor_stands(range, gear, language);
    draw_backpack_stands(range, gear, language);
    draw_ammo_racks(range, gear, language);
    draw_attachment_stands(range, gear, language);
    draw_grenade_racks(range, language);
}

fn weapon_table(
    range: &TrainingRange,
    weapons: &WeaponSprites,
    now: f32,
    language: Language,
    profiles: &WeaponProfiles,
) {
    let y = TRAINING_BENCH_Y;
    rect(20.0, y - 8.0, 440.0, 16.0, INK);
    for x in [26.0, 165.0, 310.0, 450.0] {
        rect(x, y + 6.0, 4.0, 7.0, EDGE);
    }
    rect(20.0, y - 19.0, 440.0, 18.0, color_u8!(77, 67, 56, 255));
    rect(20.0, y - 19.0, 440.0, 1.0, color_u8!(145, 121, 88, 255));
    rect(20.0, y - 2.0, 440.0, 2.0, color_u8!(113, 89, 64, 255));
    for bench in &range.benches {
        weapon_slot(bench, weapons, now, language, profiles);
    }
}

fn weapon_slot(
    bench: &WeaponBench,
    weapons: &WeaponSprites,
    now: f32,
    language: Language,
    profiles: &WeaponProfiles,
) {
    let Vec2 { x, y } = bench.pos;
    let ready = bench.ready_at <= now;
    let slot = crate::arena::SLOT_WIDTH;
    rect(x - (slot - 4.) * 0.5, y - 15.0, slot - 4., 12.0, PANEL);
    let name = profiles.name(bench.kind, language);
    let scale = ((slot - 2.) / width(name, 1.0).max(1.0)).min(1.0);
    label(
        name,
        x - width(name, scale) * 0.5,
        y,
        scale,
        if ready { IVORY } else { MUTED },
    );
    if ready {
        weapons.draw_display(bench.kind, vec2(x, y - 10.0), Vec2::X);
    } else {
        let remaining = bench.ready_at - now;
        let timer = format!("{}{}", remaining.ceil() as u32, language.text("S", "秒"));
        label(&timer, x - width(&timer, 1.0) * 0.5, y - 13.0, 1.0, GOLD);
        rect(
            x - (slot - 4.) * 0.5,
            y + 8.0,
            (slot - 4.) * (1.0 - remaining / WEAPON_RESET_TIME),
            1.0,
            GOLD,
        );
    }
}

fn target_console(nearby: bool) {
    let Vec2 { x, y } = TARGET_CONSOLE_POS;
    shadow(TARGET_CONSOLE_POS, 12.0);
    rect(x - 8.0, y - 6.0, 16.0, 10.0, INK);
    rect(x - 5.0, y - 5.0, 10.0, 7.0, EDGE);
    rect(x - 10.0, y - 17.0, 20.0, 14.0, INK);
    rect(x - 8.0, y - 15.0, 16.0, 9.0, EDGE);
    rect(x - 6.0, y - 14.0, 12.0, 6.0, PANEL);
    let light = if nearby { GOLD } else { AQUA };
    rect(x - 4.0, y - 12.0, 6.0, 1.0, light);
    rect(x - 4.0, y - 10.0, 8.0, 1.0, light);
}

fn practice_target(target: &TrainingTarget, settings: TargetSettings, now: f32) {
    let Vec2 { x, y } = target.pos.round();
    shadow(target.pos, 11.0);
    if let Some(knocked_at) = target.knocked_at {
        let elapsed = (now - knocked_at).max(0.0);
        let fall = (elapsed / 0.18).clamp(0.0, 1.0).powi(2);
        let board_height = 20.0 - 14.0 * fall;
        let top = y - 24.0 + 21.0 * fall;
        let x = x + 3.0 * fall + target.impact_offset().x;
        rect(x - 13.0, top, 27.0, board_height, INK);
        rect(
            x - 11.0,
            top + 1.0,
            23.0,
            board_height - 2.0,
            if target.flash > 0.0 { GOLD } else { EDGE },
        );
        draw_ellipse(
            x,
            top + board_height * 0.5,
            6.0,
            (board_height - 2.0) * 0.30,
            0.0,
            MUTED,
        );
        let progress = (elapsed / settings.recovery()).min(1.0);
        rect(x - 11.0, top - 5.0, 23.0, 3.0, INK);
        rect(x - 10.0, top - 4.0, 21.0 * progress, 1.0, AQUA);
        return;
    }
    rect(x - 9.0, y - 6.0, 4.0, 7.0, INK);
    rect(x + 5.0, y - 6.0, 4.0, 7.0, INK);
    rect(x - 8.0, y - 6.0, 2.0, 5.0, color_u8!(155, 108, 70, 255));
    rect(x + 6.0, y - 6.0, 2.0, 5.0, color_u8!(155, 108, 70, 255));
    let Vec2 { x, y } = target.pos.round() + target.impact_offset().round();
    rect(x - 13.0, y - 24.0, 27.0, 21.0, INK);
    rect(
        x - 11.0,
        y - 22.0,
        23.0,
        17.0,
        if target.flash > 0.0 { GOLD } else { IVORY },
    );
    let ring = if target.track().is_some() {
        color_u8!(46, 105, 130, 255)
    } else {
        INK
    };
    draw_circle(x, y - 14.0, 7.0, ring);
    draw_circle(x, y - 14.0, 5.0, IVORY);
    draw_circle(x, y - 14.0, 3.0, ring);
    draw_circle(
        x,
        y - 14.0,
        1.5,
        if target.track().is_some() {
            AQUA
        } else {
            CORAL
        },
    );
    if target.health < settings.health() || target.armor.is_intact() {
        let health = target.health as f32 / settings.health() as f32;
        rect(x - 12.0, y - 29.0, 25.0, 4.0, INK);
        rect(x - 11.0, y - 28.0, 23.0 * health, 2.0, CORAL);
        if target.armor.is_intact() {
            draw_armor_vest_icon(vec2(x + 15.0, y - 31.0), 7.0, target.armor);
        }
    }
    if target.burn.is_burning() {
        draw_burning_fx(target.pos, now);
    }
}

fn floor_seal() {
    let x = 240.0;
    let y = 138.0;
    let border = color_u8!(67, 101, 103, 255);
    let fill = color_u8!(24, 42, 51, 255);
    for row in -30i32..=30 {
        let half = 44 - (row.abs() - 13).max(0) * 2;
        rect(
            x - half as f32,
            y + row as f32,
            (half * 2 + 1) as f32,
            1.0,
            border,
        );
    }
    for row in -28i32..=28 {
        let half = 42 - (row.abs() - 13).max(0) * 2;
        rect(
            x - half as f32,
            y + row as f32,
            (half * 2 + 1) as f32,
            1.0,
            fill,
        );
    }
    diamond(x, y, 23, color_u8!(47, 77, 83, 255));
    diamond(x, y, 21, fill);
    diamond(x, y, 11, border);
    diamond(x, y, 8, fill);
    diamond(x, y, 4, border);
    rect(x - 31.0, y, 8.0, 1.0, border);
    rect(x + 24.0, y, 8.0, 1.0, border);
    for (offset_x, offset_y) in [(-34.0, 0.0), (34.0, 0.0), (0.0, -25.0), (0.0, 25.0)] {
        diamond(x + offset_x, y + offset_y, 2, color_u8!(117, 133, 106, 255));
    }
}

fn brazier(x: f32, y: f32, time: f32) {
    diamond(x, y - 2.0, 13, color_u8!(255, 176, 77, 16));
    diamond(x, y - 2.0, 8, color_u8!(255, 176, 77, 24));
    shadow(vec2(x, y + 2.0), 6.0);
    rect(x - 4.0, y - 4.0, 9.0, 5.0, INK);
    rect(x - 2.0, y - 1.0, 5.0, 2.0, color_u8!(109, 87, 70, 255));
    rect(x - 3.0, y - 5.0, 7.0, 2.0, color_u8!(213, 123, 72, 255));
    let flicker = (time * 9.0 + x * 0.08) as u32 % 3;
    rect(
        x - 1.0,
        y - 8.0 - flicker as f32,
        3.0,
        4.0 + flicker as f32,
        GOLD,
    );
    rect(x, y - 6.0, 1.0, 2.0, IVORY);
}

fn prop(obstacle: Obstacle, time: f32) {
    let Rect { x, y, w, h } = obstacle.rect;
    if obstacle.height < 10.0 {
        rect(
            x - 2.0,
            y + 1.0,
            w + 5.0,
            h + 2.0,
            color_u8!(14, 24, 33, 190),
        );
        for (offset, size, rise) in [(0.0, 9.0, 4.0), (8.0, 12.0, 7.0), (19.0, 9.0, 5.0)] {
            rect(x + offset, y + 3.0 - rise, size, 8.0 + rise, INK);
            rect(
                x + offset + 1.0,
                y + 4.0 - rise,
                size - 2.0,
                5.0,
                color_u8!(92, 111, 117, 255),
            );
            rect(
                x + offset + 1.0,
                y + 9.0 - rise,
                size - 2.0,
                rise,
                color_u8!(51, 68, 80, 255),
            );
            rect(
                x + offset + 2.0,
                y + 4.0 - rise,
                size - 5.0,
                1.0,
                color_u8!(129, 143, 140, 255),
            );
        }
        return;
    }

    rect(
        x - 3.0,
        y + 6.0,
        w + 8.0,
        h - 1.0,
        color_u8!(11, 21, 32, 180),
    );
    rect(x - 1.0, y - 2.0, w + 2.0, h + 2.0, INK);
    rect(x, y + 4.0, w, h - 5.0, color_u8!(51, 68, 79, 255));
    rect(
        x + 3.0,
        y - 22.0,
        w - 6.0,
        30.0,
        color_u8!(73, 91, 101, 255),
    );
    rect(x + 4.0, y - 18.0, 2.0, 22.0, color_u8!(106, 123, 126, 255));
    rect(x + w - 6.0, y - 20.0, 3.0, 28.0, color_u8!(39, 54, 66, 255));
    rect(x + 1.0, y - 26.0, w - 2.0, 7.0, INK);
    rect(
        x + 2.0,
        y - 25.0,
        w - 4.0,
        4.0,
        color_u8!(124, 137, 136, 255),
    );
    rect(
        x + 5.0,
        y - 16.0,
        w - 10.0,
        12.0,
        color_u8!(26, 47, 57, 255),
    );
    let glow = if ((time * 2.0) as u32).is_multiple_of(2) {
        AQUA
    } else {
        color_u8!(89, 188, 177, 255)
    };
    diamond(x + w * 0.5, y - 10.0, 3, glow);
    rect(x + 2.0, y + 7.0, w - 4.0, 2.0, color_u8!(94, 111, 116, 255));
}

fn creature(enemy: &Enemy, time: f32) {
    let p = enemy.pos.round();
    if enemy.age < ENEMY_SPAWN_TIME {
        let radius = (4.0 + enemy.age * 21.0).round();
        draw_rectangle_lines(
            p.x - radius,
            p.y - radius,
            radius * 2.0,
            radius * 2.0,
            1.0,
            CORAL,
        );
        diamond(p.x, p.y, 2, CORAL);
        return;
    }

    let bob = (enemy.age * 10.0).sin().round();
    let pale = if enemy.hit > 0.0 { IVORY } else { CORAL };
    match enemy.kind {
        EnemyKind::Skitter => {
            let y = p.y - 8.0 + bob;
            rect(p.x - 8.0, y - 1.0, 17.0, 8.0, INK);
            rect(p.x - 6.0, y - 4.0, 13.0, 13.0, INK);
            rect(p.x - 5.0, y - 3.0, 11.0, 10.0, color_u8!(108, 57, 94, 255));
            rect(p.x - 4.0, y - 2.0, 9.0, 4.0, pale);
            rect(p.x - 3.0, y, 2.0, 2.0, INK);
            rect(p.x + 2.0, y, 2.0, 2.0, INK);
            rect(p.x - 7.0, y + 5.0, 3.0, 2.0, pale);
            rect(p.x + 5.0, y + 5.0, 3.0, 2.0, pale);
        }
        EnemyKind::Sentinel => {
            let y = p.y - 9.0 + bob;
            diamond(p.x, y, 10, INK);
            diamond(p.x, y, 8, VIOLET);
            diamond(p.x, y, 6, color_u8!(67, 52, 103, 255));
            diamond(p.x, y, 3, pale);
            rect(p.x, y - 2.0, 1.0, 3.0, IVORY);
            if enemy.windup > 0.0 {
                let distance = 13.0 + enemy.windup * 13.0;
                diamond(p.x - distance, y, 2, GOLD);
                diamond(p.x + distance, y, 2, GOLD);
            }
        }
    }
    if enemy.burn.is_burning() {
        draw_burning_fx(enemy.pos, time);
    }
}

fn projectile(bolt: &Bolt) {
    let point = bolt.pos - Vec2::Y * ENEMY_BOLT_HEIGHT;
    let tail = point - bolt.velocity.normalize_or_zero() * 4.0;
    draw_line(
        tail.x.round(),
        tail.y.round(),
        point.x.round(),
        point.y.round(),
        2.0,
        CORAL,
    );
    diamond(point.x, point.y, 2, CORAL);
    rect(point.x, point.y, 2.0, 1.0, IVORY);
}

fn saber_trail(origin: Vec2, aim: Vec2, blade: &crate::weapon::Dagger, reach: f32) {
    let Some(t) = blade.slash_phase() else { return };
    let arc = crate::balance::combat_balance().slash_arc_deg.to_radians()
        * if aim.x < 0. { -1. } else { 1. };
    let point = |x: f32| origin + aim.rotate(Vec2::from_angle((x - 0.5) * arc)) * reach;
    let mut a = point((t - 0.5).max(0.));
    for i in 1..=18 {
        let k = i as f32 / 18.;
        let b = point((t - 0.5 * (1. - k)).max(0.));
        draw_line(a.x, a.y, b.x, b.y, 2., Color::new(1., 0.89, 0.56, k * 0.85));
        a = b;
    }
}
fn dagger_trail(origin: Vec2, aim: Vec2, opacity: f32, reach: f32) {
    let side = vec2(-aim.y, aim.x);
    for (across, start, tip) in [(-2.0, 12.0, reach), (3.0, 10.0, reach - 4.0)] {
        if start >= tip {
            continue;
        }
        let a = (origin + aim * start + side * across).round();
        let b = (origin + aim * tip + side * across).round();
        draw_line(
            a.x,
            a.y,
            b.x,
            b.y,
            1.0,
            Color {
                a: opacity * 0.78,
                ..IVORY
            },
        );
    }
}

fn draw_carbine_effects(
    effects: &CarbineEffects,
    weapons: &WeaponSprites,
    fog: Option<WorldVision<'_>>,
    player_grip: Option<Vec2>,
) {
    let effect_visible = |pos: Vec2| {
        fog.is_none_or(|fog| {
            player_grip.is_some_and(|grip| grip.distance_squared(pos) <= 28.0 * 28.0)
                || fog.is_world_visible(pos)
                || fog.is_world_visible(pos + Vec2::Y * GRIP_HEIGHT)
        })
    };
    for casing in &effects.casings {
        if casing.height > 0.0 && fog.is_none_or(|fog| fog.is_world_visible(casing.ground)) {
            draw_casing(casing);
        }
    }
    for magazine in &effects.magazines {
        if magazine.height > 0.0 && fog.is_none_or(|fog| fog.is_world_visible(magazine.ground)) {
            draw_dropped_magazine(weapons, magazine);
        }
    }
    for smoke in &effects.smoke {
        if !effect_visible(smoke.pos) {
            continue;
        }
        let progress = smoke.age / SMOKE_TIME;
        let size = 2.0 + 4.0 * progress;
        let color = Color {
            a: 0.62 * (1.0 - progress),
            ..MUTED
        };
        rect(
            smoke.pos.x - size * 0.5,
            smoke.pos.y - size * 0.5,
            size,
            size,
            color,
        );
    }
    for shot in &effects.shots {
        if !effect_visible(shot.muzzle) {
            continue;
        }
        let muzzle = shot.muzzle.round();
        if shot.age < FLASH_TIME {
            let strength = (1.0 - shot.age / FLASH_TIME) * shot.intensity;
            let side = vec2(-shot.aim.y, shot.aim.x);
            let core = muzzle + shot.aim * 2.0;
            let flare = Color {
                a: strength.min(1.),
                ..color_u8!(255, 153, 48, 255)
            };
            draw_triangle(
                (core - side * 4.0).round(),
                (core + side * 4.0).round(),
                (core + shot.aim * (5.0 + strength * 5.0)).round(),
                flare,
            );
            draw_triangle(
                (muzzle - side * 2.0).round(),
                (muzzle + side * 2.0).round(),
                (core + shot.aim * 5.0).round(),
                Color {
                    a: strength.min(1.),
                    ..IVORY
                },
            );
        }
    }
}

fn loose_part_shadow(part: &LoosePart, size: f32) {
    let pos = part.ground.round();
    let opacity = 0.52 / (1.0 + part.height * 0.05);
    rect(
        pos.x - size * 0.5,
        pos.y,
        size,
        1.0,
        Color { a: opacity, ..INK },
    );
}

fn draw_dropped_magazine(weapons: &WeaponSprites, magazine: &LoosePart) {
    let center = magazine.ground - Vec2::Y * magazine.height;
    if magazine.magazine_kind == Some(WeaponKind::S686) {
        let axis = Vec2::from_angle(magazine.angle);
        let a = (magazine.life / 0.6).min(1.);
        for (from, to, width, color) in [
            (-2.5, 2.5, 3., INK),
            (-1., 2.5, 1.6, CORAL),
            (-2.5, -1., 2., GOLD),
        ] {
            let p = center + axis * from;
            let q = center + axis * to;
            draw_line(p.x, p.y, q.x, q.y, width, Color { a, ..color });
        }
        return;
    }
    if let Some(kind) = magazine.magazine_kind
        && kind.magazine_art().is_none()
    {
        let pistol = kind
            .asset_index()
            .is_some_and(|i| crate::weapon::FIREARMS[i].group == "pistols");
        draw_box_magazine(
            center,
            Vec2::from_angle(magazine.angle),
            pistol,
            (magazine.life / 0.6).min(1.),
        );
        return;
    }
    weapons.draw_magazine(
        magazine.magazine_kind.unwrap(),
        magazine.magazine_plate,
        magazine.magazine_left,
        center,
        magazine.angle,
        Color {
            a: (magazine.life / 0.6).min(1.0),
            ..WHITE
        },
    );
}

fn draw_casing(casing: &LoosePart) {
    let center = casing.ground - Vec2::Y * casing.height;
    let axis = Vec2::from_angle(casing.angle) * 1.6;
    let from = (center - axis).round();
    let to = (center + axis).round();
    let opacity = (casing.life / 0.5).min(1.0);
    draw_line(from.x, from.y, to.x, to.y, 2.5, Color { a: opacity, ..INK });
    draw_line(
        from.x,
        from.y,
        to.x,
        to.y,
        1.2,
        Color { a: opacity, ..GOLD },
    );
    draw_line(from.x, from.y, center.x, center.y, 1., Color { a: opacity, ..WHITE });
}

fn damage_popup(popup: &DamagePopup, world_width: f32) {
    let age = popup.age;
    let center = popup.origin + popup.velocity * age + Vec2::Y * (126.0 * age * age);
    let scale = 0.60 + 0.65 * (age / 0.16).min(1.0);
    let text = damage_text(u64::from(popup.amount));
    let text_width = width(&text, scale);
    let max_x = (world_width - text_width - 3.0).max(3.0);
    let x = (center.x - text_width * 0.5)
        .clamp(3.0, max_x)
        .round();
    let y = center.y.round();
    let opacity = ((DAMAGE_POPUP_TIME - age) / 0.22).clamp(0.0, 1.0);
    outlined_label(&text, x, y, scale, Color { a: opacity, ..GOLD });
}

fn outlined_label(text: &str, x: f32, y: f32, scale: f32, color: Color) {
    let outline = Color {
        a: color.a * 0.82,
        ..INK
    };
    for (dx, dy) in [(-0.65, 0.0), (0.65, 0.0), (0.0, -0.65), (0.0, 0.65)] {
        label(text, x + dx, y + dy, scale, outline);
    }
    label(text, x, y, scale, color);
}

fn damage_text(units: u64) -> String {
    let scale = u64::from(HEALTH_UNITS_PER_POINT);
    let whole = units / scale;
    let fraction = units % scale;
    if fraction == 0 {
        whole.to_string()
    } else if fraction % 10 == 0 {
        format!("{whole}.{}", fraction / 10)
    } else {
        format!("{whole}.{fraction:02}")
    }
}

thread_local! {
    static INV_KEY_LABEL: std::cell::RefCell<String> = std::cell::RefCell::new("TAB".to_owned());
}

pub(crate) fn set_inventory_key_label(label: &str) {
    INV_KEY_LABEL.with(|cell| {
        let mut s = cell.borrow_mut();
        if s.as_str() != label {
            s.clear();
            s.push_str(label);
        }
    });
}

pub(crate) fn inventory_key_label() -> String {
    INV_KEY_LABEL.with(|cell| cell.borrow().clone())
}

fn draw_soft_edge_vignette(thickness: f32, edge_col: Color) {
    let clear = Color::new(edge_col.r, edge_col.g, edge_col.b, 0.0);
    let t = thickness;
    let quad = |p0: Vec2, c0: Color, p1: Vec2, c1: Color, p2: Vec2, c2: Color, p3: Vec2, c3: Color| {
        draw_mesh(&Mesh {
            vertices: vec![
                Vertex::new(p0.x, p0.y, 0.0, 0.0, 0.0, c0),
                Vertex::new(p1.x, p1.y, 0.0, 1.0, 0.0, c1),
                Vertex::new(p2.x, p2.y, 0.0, 1.0, 1.0, c2),
                Vertex::new(p3.x, p3.y, 0.0, 0.0, 1.0, c3),
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: None,
        });
    };
    // Top
    quad(vec2(0., 0.), edge_col, vec2(WIDTH, 0.), edge_col, vec2(WIDTH, t), clear, vec2(0., t), clear);
    // Bottom
    quad(vec2(0., HEIGHT - t), clear, vec2(WIDTH, HEIGHT - t), clear, vec2(WIDTH, HEIGHT), edge_col, vec2(0., HEIGHT), edge_col);
    // Left
    quad(vec2(0., 0.), edge_col, vec2(t, 0.), clear, vec2(t, HEIGHT), clear, vec2(0., HEIGHT), edge_col);
    // Right
    quad(vec2(WIDTH - t, 0.), clear, vec2(WIDTH, 0.), edge_col, vec2(WIDTH, HEIGHT), edge_col, vec2(WIDTH - t, HEIGHT), clear);
}

/// Renders crisp `存活` + faded-in `击杀` boxes on top of the open backpack header.
pub fn draw_alive_kills_on_bag(game: &Game, language: Language) {
    if let Some(b) = &game.battle
        && !matches!(game.phase, Phase::Won | Phase::Lost)
        && b.human_respawn_remaining().is_none()
    {
        // h = 11.0 at y = 1.5 -> bottom = 12.5 < 14.0 (crisp gap above VICINITY_RECT/BAG_RECT).
        // x = 76.0 keeps plenty of room after English "INVENTORY".
        draw_alive_kills_boxes(game, b, language, 76.0, 1.5, true, true, 11.0);
    }
}

fn draw_alive_kills_boxes(
    game: &Game,
    b: &Battle,
    language: Language,
    x: f32,
    y: f32,
    reveal: bool,
    show_alive: bool,
    box_h: f32,
) {
    thread_local! {
        static KILLS_FADE: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((0.0, 0.0)) };
        static LAST_KILLS: std::cell::Cell<Option<u16>> = const { std::cell::Cell::new(None) };
    }
    let human_idx = match game.map {
        Map::Skirmish(setup) => setup.human(),
        _ => None,
    }
    .or_else(|| {
        b.fighters.iter().position(|s| {
            s.as_ref()
                .is_some_and(|f| f.slot.role == crate::editor::combat::Role::Human)
        })
    });
    let kills = human_idx.map_or(0, |i| b.stats[i].eliminations);
    let kill_inc = matches!(LAST_KILLS.get(), Some(prev) if kills > prev);
    LAST_KILLS.set(Some(kills));

    let dt = get_frame_time().clamp(0.0, 0.1);
    let (mut alpha, mut hold) = KILLS_FADE.get();
    if reveal || kill_inc {
        hold = 3.0;
        if cfg!(feature = "review") {
            alpha = 1.0;
        } else {
            alpha = (alpha + dt / 0.18).min(1.0);
        }
    } else if hold > 0.0 {
        hold = (hold - dt).max(0.0);
    } else {
        alpha = (alpha - dt / 0.35).max(0.0);
    }
    KILLS_FADE.set((alpha, hold));

    let sc = if box_h <= 11.5 { 0.58 } else { 0.64 };
    let th = crate::pixel_text::height("A", sc);
    let light_hud = box_h > 11.5;
    let (bg_base, border_base, alive_col, kills_col) = if light_hud {
        (
            color_u8!(238, 243, 248, 168),
            color_u8!(38, 48, 60, 140),
            color_u8!(22, 28, 36, 245),
            color_u8!(176, 114, 14, 250),
        )
    } else {
        (
            with_alpha(SURFACE_1, 0.88),
            BORDER_SUBTLE,
            TEXT_PRIMARY,
            ACCENT_GOLD,
        )
    };
    let mut next_x = x.round();
    if show_alive && b.facility.is_none() {
        let alive_txt = format!("{} {}", language.text("ALIVE", "存活"), b.survivors());
        let alive_w = (width(&alive_txt, sc) + 8.0).ceil();
        let alive_r = Rect::new(next_x, y.round(), alive_w, box_h);
        draw_flat_panel(alive_r, bg_base, border_base);
        label(
            &alive_txt,
            (alive_r.x + 4.0).round(),
            (alive_r.y + (alive_r.h - th) * 0.5).round(),
            sc,
            alive_col,
        );
        next_x = (alive_r.right() + 4.0).round();
    }

    if alpha > 0.01 {
        let kills_txt = format!("{} {}", language.text("KILLS", "击杀"), kills);
        let kills_w = (width(&kills_txt, sc) + 8.0).ceil();
        let kills_r = Rect::new(next_x, y.round(), kills_w, box_h);
        draw_flat_panel(
            kills_r,
            Color::new(bg_base.r, bg_base.g, bg_base.b, bg_base.a * alpha),
            Color::new(border_base.r, border_base.g, border_base.b, border_base.a * alpha),
        );
        label(
            &kills_txt,
            (kills_r.x + 4.0).round(),
            (kills_r.y + (kills_r.h - th) * 0.5).round(),
            sc,
            Color::new(kills_col.r, kills_col.g, kills_col.b, kills_col.a * alpha),
        );
    }
}

fn draw_boost_bar(x: f32, y: f32, w: f32, h: f32, boost_frac: f32, boost_tier: u8) {
    draw_rectangle(x, y, w, h, color_u8!(12, 16, 22, 165));
    let segs: [(f32, f32, Color); 4] = [
        (0.00, 0.20, color_u8!(230, 180, 80, 255)),
        (0.20, 0.60, color_u8!(242, 164, 56, 255)),
        (0.60, 0.90, color_u8!(246, 130, 36, 255)),
        (0.90, 1.00, color_u8!(255, 94, 36, 255)),
    ];
    for (start, end, col) in segs {
        if boost_frac <= start {
            break;
        }
        let filled_end = boost_frac.min(end);
        let x0 = x + (w * start).round();
        let x1 = x + (w * filled_end).round();
        if x1 > x0 {
            draw_rectangle(x0, y, x1 - x0, h, col);
        }
    }
    for split in [0.20f32, 0.60, 0.90] {
        draw_rectangle(
            x + (w * split).round(),
            y,
            0.75,
            h,
            color_u8!(12, 16, 22, 230),
        );
    }
    draw_rectangle_lines(
        x - 0.5,
        y - 0.5,
        w + 1.0,
        h + 1.0,
        0.5,
        color_u8!(12, 16, 22, 210),
    );
    // Tier 3/4 crisp 2x2 warm-amber speed pip at right end of boost bar.
    if boost_tier >= 3 {
        draw_rectangle(x + w + 2.0, y + 0.25, 2.0, 2.0, color_u8!(255, 168, 56, 255));
    }
}

fn update_and_draw_damage_feedback(game: &Game, world_view: MapView, suppress: bool) -> f32 {
    #[derive(Clone, Copy)]
    struct Track {
        init: bool,
        prev_hp: f32,
        prev_armor: u32,
        hit_dir: Option<Vec2>,
        hit_timer: f32,
        env_flash_timer: f32,
        last_hit_stamp: f32,
        armor_only: bool,
        shatter_timer: f32,
    }
    thread_local! {
        static TRACK: std::cell::Cell<Track> = const {
            std::cell::Cell::new(Track {
                init: false,
                prev_hp: 0.0,
                prev_armor: 0,
                hit_dir: None,
                hit_timer: 0.0,
                env_flash_timer: 0.0,
                last_hit_stamp: -100.0,
                armor_only: false,
                shatter_timer: 0.0,
            })
        };
    }
    let dt = get_frame_time().clamp(0.0, 0.1);
    let mut t = TRACK.get();
    if suppress || !game.has_live_player() {
        t.init = false;
        t.hit_timer = 0.0;
        t.env_flash_timer = 0.0;
        t.shatter_timer = 0.0;
        TRACK.set(t);
        return 0.0;
    }
    let max_hp = crate::editor::combat::max_hp();
    let hp = game
        .battle
        .as_ref()
        .and_then(|b| b.human())
        .map_or(game.player_health_ratio() * max_hp, |f| f.hp);
    let armor = game.player.armor.durability_units;
    if t.init {
        let hp_drop = hp < t.prev_hp - 0.1;
        let armor_drop = armor < t.prev_armor;
        if hp_drop || armor_drop {
            // Only point toward an attacker when a real hostile entity hit occurred within 1.1s.
            // Environmental ticks (storm/drown/burn) never reveal enemy positions.
            let real_dir = game.last_hit_from.and_then(|(src_pos, hit_time)| {
                let age = game.time - hit_time;
                if hit_time != t.last_hit_stamp && (0.0..=1.1).contains(&age) {
                    t.last_hit_stamp = hit_time;
                    (src_pos - game.player.pos).try_normalize()
                } else {
                    None
                }
            });
            if let Some(dir) = real_dir {
                t.hit_dir = Some(dir);
                t.hit_timer = 0.85;
                t.armor_only = !hp_drop && armor_drop;
            } else {
                t.hit_dir = None;
                t.env_flash_timer = 0.28;
            }
        }
        if t.prev_armor > 0 && armor == 0 {
            t.shatter_timer = 0.60;
        }
    }
    t.init = true;
    t.prev_hp = hp;
    t.prev_armor = armor;
    if t.env_flash_timer > 0.0 {
        t.env_flash_timer = (t.env_flash_timer - dt).max(0.0);
        let alpha = (t.env_flash_timer / 0.28).clamp(0.0, 1.0);
        draw_soft_edge_vignette(10.0, Color::new(0.86, 0.20, 0.20, 0.18 * alpha));
    }
    if t.hit_timer > 0.0 {
        t.hit_timer = (t.hit_timer - dt).max(0.0);
        let alpha = (t.hit_timer / 0.85).clamp(0.0, 1.0);
        let base_col = if t.armor_only {
            SEMANTIC_OXYGEN
        } else {
            SEMANTIC_DANGER
        };
        let col = with_alpha(base_col, 0.88 * alpha);
        let center = world_view.screen_at(game.player.pos - Vec2::Y * 10.0);
        let r = 26.0;
        if let Some(world_dir) = t.hit_dir {
            let sdir = world_view.screen_direction(world_dir).normalize_or_zero();
            if sdir != Vec2::ZERO {
                let ang = sdir.y.atan2(sdir.x);
                let half_span = 0.58;
                let segs = 12usize;
                let mut prev = center + Vec2::from_angle(ang - half_span) * r;
                for s in 1..=segs {
                    let a = ang - half_span + (s as f32 / segs as f32) * (half_span * 2.0);
                    let next = center + Vec2::from_angle(a) * r;
                    draw_line(prev.x, prev.y, next.x, next.y, 1.5, col);
                    prev = next;
                }
            }
        }
    }
    if t.shatter_timer > 0.0 {
        t.shatter_timer = (t.shatter_timer - dt).max(0.0);
    }
    let shatter = t.shatter_timer;
    TRACK.set(t);
    shatter
}

fn update_and_draw_contextual_tips(
    game: &Game,
    b: &Battle,
    lang: Language,
    map_key: &str,
    dive_key: &str,
) {
    thread_local! {
        static TIP: std::cell::RefCell<Option<(Language, String, f32, bool)>> = const { std::cell::RefCell::new(None) };
    }
    let dt = get_frame_time().clamp(0.0, 0.1);
    let can_dive=b.board.deep(game.player.pos) && !b.aboard(game.player.pos) && game.player.height<=0.;
    TIP.with(|cell| {
        let mut cur = cell.borrow_mut();
        if let Some((cached_lang, _, rem, dive)) = cur.as_mut() {
            if *cached_lang != lang || (*dive && !can_dive) {
                *cur = None;
            } else {
                *rem -= dt;
                if *rem <= 0.0 {
                    *cur = None;
                }
            }
        }
        if b.aboard(game.player.pos) {return;}
        if cur.is_none() {
            let seen = seen_tips_mask();
            let has_med = game.player.inventory.items.iter().any(|e| {
                matches!(e.kind, crate::inventory::InvItemKind::Med(_, 1..))
            });
            let in_grass = b.board.cover(
                crate::editor::board::cell(game.player.pos),
            );
            if seen & (1 << 0) == 0
                && game.player_health_ratio() < crate::inventory::Treatment::HEAL_CAP_RATIO
                && has_med
            {
                mark_tip_seen(1 << 0);
                *cur = Some((
                    lang,
                    lang.text(
                        "5/6 heal to 70% · 7 Drink to full (H Smart Med)",
                        "按 5/6 回血至70%，按 7 喝饮料回满加速（H 智能用药）",
                    )
                    .to_owned(),
                    4.0, false,
                ));
            } else if seen & (1 << 1) == 0 && can_dive {
                mark_tip_seen(1 << 1);
                let msg = match lang {
                    Language::English => {
                        format!("Hold {dive_key} to dive underwater · watch O2 bar")
                    }
                    Language::SimplifiedChinese => {
                        format!("按住 {dive_key} 潜入水底避弹，注意右下氧气条")
                    }
                };
                *cur = Some((lang, msg, 4.0, true));
            } else if seen & (1 << 2) == 0 && in_grass {
                mark_tip_seen(1 << 2);
                *cur = Some((
                    lang,
                    lang.text(
                        "Hold still 2s in tall grass to conceal",
                        "草丛静止 2 秒进入隐蔽态",
                    )
                    .to_owned(),
                    4.0, false,
                ));
            } else if seen & (1 << 3) == 0 && b.time < 8.0 {
                mark_tip_seen(1 << 3);
                let msg = match lang {
                    Language::English => format!("Press {map_key} to toggle tactical map"),
                    Language::SimplifiedChinese => format!("按 {map_key} 开关战术全图"),
                };
                *cur = Some((lang, msg, 4.0, false));
            }
        }
        if let Some((_, text, rem, _)) = cur.as_ref() {
            let alpha = (*rem / 0.5).min((4.0 - *rem) / 0.25).clamp(0.0, 1.0);
            draw_flat_toast(text, ToastTone::Info, alpha);
        }
    });
}

fn hud(game: &Game, weapons: &WeaponSprites, language: Language, shatter_flash: f32) {
    let y = HEIGHT - 26.0;
    let ratio = game.player_health_ratio();
    let trail = game.health_trail.clamp(ratio, 1.0);
    let boost_frac = game.player.inventory.treatment.boost_fraction();
    let has_boost = game.player.inventory.treatment.boost > 0;

    // Ultra-clean borderless-tray HP bar: zero chunky outer tray, zero double border —
    // just the sleek 104x8 ivory bar with ONE single razor-thin 0.75px dark outline directly hugging it.
    let bar_x = 12.0;
    let bar_y = HEIGHT - 19.0;
    let bar_w = 104.0;
    let bar_h = 8.0;
    let burning = game.is_player_burning();

    // Subtle translucent dark backing directly inside the bar footprint (visible on missing HP).
    draw_rectangle(bar_x, bar_y, bar_w, bar_h, color_u8!(12, 16, 22, 168));

    if trail > ratio {
        let trail_x = bar_x + (bar_w * ratio).floor();
        let trail_w = (bar_w * trail - (bar_w * ratio).floor()).max(1.0);
        draw_rectangle(
            trail_x,
            bar_y,
            trail_w.min(bar_x + bar_w - trail_x),
            bar_h,
            color_u8!(220, 68, 70, 215),
        );
    }

    let low = ratio > 0.0 && ratio <= 0.28;
    let (fill_top, fill_bot) = if low {
        if ((game.time * 8.0) as u32).is_multiple_of(2) {
            (color_u8!(248, 92, 92, 255), color_u8!(196, 48, 52, 255))
        } else {
            (color_u8!(214, 62, 66, 255), color_u8!(164, 34, 40, 255))
        }
    } else {
        (color_u8!(248, 246, 238, 255), color_u8!(212, 220, 226, 255))
    };
    let fill_w = (bar_w * ratio).round().clamp(0.0, bar_w);
    if fill_w > 0.0 {
        draw_mesh(&Mesh {
            vertices: vec![
                Vertex::new(bar_x, bar_y, 0.0, 0.0, 0.0, fill_top),
                Vertex::new(bar_x + fill_w, bar_y, 0.0, 1.0, 0.0, fill_top),
                Vertex::new(bar_x + fill_w, bar_y + bar_h, 0.0, 1.0, 1.0, fill_bot),
                Vertex::new(bar_x, bar_y + bar_h, 0.0, 0.0, 1.0, fill_bot),
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: None,
        });
        draw_rectangle(
            bar_x,
            bar_y,
            fill_w,
            0.75,
            if low {
                color_u8!(255, 148, 148, 255)
            } else {
                WHITE
            },
        );
    }

    // Crisp 70% medical cap full-height notch + subtle 25% / 50% micro-ticks.
    let notch70 = bar_x + (bar_w * crate::inventory::Treatment::HEAL_CAP_RATIO).round();
    draw_rectangle(notch70, bar_y, 0.75, bar_h, color_u8!(14, 19, 28, 195));
    for frac in [0.25f32, 0.50] {
        draw_rectangle(
            bar_x + (bar_w * frac).round(),
            bar_y + bar_h - 2.2,
            0.75,
            2.2,
            color_u8!(14, 19, 28, 145),
        );
    }

    // Single razor-thin outer outline directly hugging the HP bar (no thick outer tray!).
    let outline_col = if burning {
        if ((game.time * 12.0) as u32).is_multiple_of(2) {
            color_u8!(255, 118, 36, 235)
        } else {
            color_u8!(235, 68, 32, 235)
        }
    } else {
        color_u8!(12, 16, 22, 220)
    };
    draw_rectangle_lines(
        bar_x - 0.5,
        bar_y - 0.5,
        bar_w + 1.0,
        bar_h + 1.0,
        0.75,
        outline_col,
    );

    // PUBG 4-stage Energy/Boost Bar directly BELOW the HP bar (only shown while boost > 0).
    // Ultra-thin 2.5px bar with single 0.5px outline and 20% / 60% / 90% PUBG segment dividers.
    if has_boost {
        draw_boost_bar(
            bar_x,
            bar_y + bar_h + 2.5,
            bar_w,
            2.5,
            boost_frac,
            game.player.inventory.treatment.boost_tier(),
        );
    }

    let stack_bottom = bar_y - 4.0;
    let mut right_cursor = bar_x + bar_w + 4.0;
    if game.player.armor.is_intact() {
        draw_armor_vest_icon(
            vec2(right_cursor, bar_y - 1.0),
            bar_h + 2.0,
            game.player.armor,
        );
        right_cursor += 16.0;
    } else if shatter_flash > 0.0 {
        let pulse = 0.45 + 0.55 * (game.time * 24.0).sin().abs();
        let a = (shatter_flash / 0.60).clamp(0.0, 1.0) * pulse;
        let ox = right_cursor.round();
        let oy = (bar_y - 1.0).round();
        draw_rectangle_lines(ox, oy, 8.0, 9.0, 1.0, with_alpha(SEMANTIC_DANGER, a));
        draw_line(ox + 1.0, oy + 1.0, ox + 7.0, oy + 8.0, 1.0, with_alpha(SEMANTIC_DANGER, a));
        draw_line(ox + 7.0, oy + 1.0, ox + 1.0, oy + 8.0, 1.0, with_alpha(SEMANTIC_DANGER, a));
        right_cursor += 16.0;
    }

    // Dynamic vertical oxygen bar: exact same height as HP bar, razor-thin 0.5px outline, hidden at 100%.
    if game.player.oxygen < 0.999 {
        let o = game.player.oxygen.clamp(0.0, 1.0);
        let ox_rect = Rect::new(right_cursor, bar_y, 3.0, bar_h);
        draw_rectangle(ox_rect.x, ox_rect.y, ox_rect.w, ox_rect.h, color_u8!(12, 16, 22, 168));
        let fill_h = (ox_rect.h * o).clamp(0.0, ox_rect.h);
        if fill_h > 0.0 {
            let ox_col = if o < 0.20 {
                SEMANTIC_DANGER
            } else {
                SEMANTIC_OXYGEN
            };
            draw_rectangle(
                ox_rect.x,
                ox_rect.bottom() - fill_h,
                ox_rect.w,
                fill_h,
                ox_col,
            );
        }
        draw_rectangle_lines(
            ox_rect.x - 0.5,
            ox_rect.y - 0.5,
            ox_rect.w + 1.0,
            ox_rect.h + 1.0,
            0.5,
            color_u8!(12, 16, 22, 220),
        );
    }

    let hp_rect = Rect::new(bar_x, bar_y, bar_w, bar_h);

    // Teammate mini HP bars stacked upward above Player HP bar:
    // Exact proportions: width = 2/5 player bar (40px), height = 1/3 player bar (4px).
    if let Some(b) = &game.battle {
        let human_idx = match game.map {
            Map::Skirmish(setup) => setup.human(),
            _ => None,
        }
        .or_else(|| {
            b.fighters.iter().position(|s| {
                s.as_ref()
                    .is_some_and(|f| f.slot.role == crate::editor::combat::Role::Human)
            })
        });
        if let Some(hi) = human_idx {
            let my_team = b.team_of(hi);
            let mate_w = (hp_rect.w * 0.40).round();
            let mate_h = 4.0;
            let name_scale = (mate_h / crate::pixel_text::height("A", 1.0).max(1.0)).clamp(0.46, 0.70);
            let name_h = crate::pixel_text::height("A", name_scale).ceil();
            let step = mate_h + name_h + 4.0;
            let max_hp = crate::editor::combat::max_hp().max(1.0);
            let mut cursor_y = stack_bottom - mate_h;
            for (i, slot) in b.fighters.iter().enumerate() {
                if i == hi || b.team_of(i) != my_team {
                    continue;
                }
                if b.survival.is_some() && i >= crate::editor::combat::guards::FIRST {
                    continue;
                }
                let Some(f) = slot.as_ref() else {
                    continue;
                };
                if cursor_y - name_h < 176.0 {
                    break;
                }
                let name = fighter_display_name(b, i, language);
                let alive = f.hp > 0.0;
                let frac = (f.hp / max_hp).clamp(0.0, 1.0);
                let bar_r = Rect::new(hp_rect.x, cursor_y.round(), mate_w, mate_h);
                outlined_label(
                    &name,
                    bar_r.x,
                    (bar_r.y - name_h - 1.0).round(),
                    name_scale,
                    if alive { TEXT_PRIMARY } else { TEXT_DISABLED },
                );
                draw_rectangle(bar_r.x, bar_r.y, bar_r.w, bar_r.h, color_u8!(12, 16, 22, 195));
                let inner_w = (bar_r.w - 1.0).max(1.0);
                let fw = (inner_w * frac).round().clamp(0.0, inner_w);
                if fw > 0.0 {
                    let col = if frac < 0.30 {
                        SEMANTIC_DANGER
                    } else {
                        TEXT_PRIMARY
                    };
                    draw_rectangle(bar_r.x + 0.5, bar_r.y + 0.5, fw, 3.0, col);
                }
                draw_rectangle_lines(
                    bar_r.x,
                    bar_r.y,
                    bar_r.w,
                    bar_r.h,
                    0.5,
                    BORDER_SUBTLE,
                );
                cursor_y -= step;
            }
        }
    }

    draw_loadout_hud(game, weapons, language, y);
    draw_fire_mode_toast(language);
}

thread_local! {
    /// Bottom-center fire-mode fade toast: (mode_code, age_secs).
    /// mode_code: 0 = Disabled, 1 = Single, 2 = Burst, 3 = Auto.
    static FIRE_MODE_TOAST: std::cell::Cell<Option<(u8, f32)>> = const { std::cell::Cell::new(None) };
}

/// Trigger bottom-center fire-mode fade banner (fade-in -> 1.5s hold -> fade-out),
/// even for firearms that only have a single enabled fire mode.
pub fn trigger_fire_mode_toast(game: &Game) {
    use crate::gun_settings::FireMode;
    let mode = match game.player.weapon {
        Some(WeaponKind::Shotgun) => Some(game.player.shotgun.fire_control.mode()),
        Some(WeaponKind::Crossbow) => Some(game.player.crossbow.fire_control.mode()),
        Some(w) if w.magazine_fed() => Some(game.player.carbine.fire_control.mode()),
        _ => None,
    };
    let Some(active_mode) = mode else {
        return;
    };
    let code = match active_mode {
        Some(FireMode::Single) => 1,
        Some(FireMode::Burst) => 2,
        Some(FireMode::Auto) => 3,
        None => 0,
    };
    FIRE_MODE_TOAST.set(Some((code, 0.0)));
}

fn draw_fire_mode_toast(language: Language) {
    let Some((code, age)) = FIRE_MODE_TOAST.get() else {
        return;
    };
    let dt = get_frame_time().clamp(0.0, 0.1);
    let next_age = age + dt;
    const FADE_IN: f32 = 0.15;
    const HOLD: f32 = 1.50;
    const FADE_OUT: f32 = 0.35;
    const TOTAL: f32 = FADE_IN + HOLD + FADE_OUT;
    if next_age >= TOTAL {
        FIRE_MODE_TOAST.set(None);
        return;
    }
    FIRE_MODE_TOAST.set(Some((code, next_age)));

    let alpha = if next_age < FADE_IN {
        (next_age / FADE_IN).clamp(0.0, 1.0)
    } else if next_age < FADE_IN + HOLD {
        1.0
    } else {
        (1.0 - (next_age - FADE_IN - HOLD) / FADE_OUT).clamp(0.0, 1.0)
    };
    let slide = if next_age < FADE_IN {
        (1.0 - alpha) * 3.0
    } else {
        0.0
    };

    let txt = match code {
        1 => language.text("SINGLE", "单发"),
        2 => language.text("BURST", "三连发"),
        3 => language.text("AUTO", "全自动"),
        _ => language.text("DISABLED", "射击已停用"),
    };
    let sc = 0.66;
    let tw = width(txt, sc);
    let th = crate::pixel_text::height(txt, sc);
    let icon_w = 11.0;
    let pad_x = 6.0;
    let pill_w = (pad_x * 2.0 + icon_w + 4.0 + tw).ceil();
    let pill_h = 15.0;
    let px = ((WIDTH - pill_w) * 0.5).round();
    let py = (HEIGHT - 25.0 + slide).round();
    let r = Rect::new(px, py, pill_w, pill_h);

    let bg = Color::new(238. / 255., 243. / 255., 248. / 255., (178. / 255.) * alpha);
    let border = Color::new(38. / 255., 48. / 255., 60. / 255., (145. / 255.) * alpha);
    let ink = Color::new(22. / 255., 28. / 255., 36. / 255., (245. / 255.) * alpha);
    let accent = if code == 0 {
        Color::new(204. / 255., 48. / 255., 52. / 255., alpha)
    } else {
        Color::new(196. / 255., 126. / 255., 16. / 255., alpha)
    };
    draw_flat_panel(r, bg, border);

    // Compact bullet-pip indicator inside the toast
    let ix = (r.x + pad_x).round();
    let iy = (r.y + (r.h - 7.0) * 0.5).round();
    match code {
        1 => {
            draw_rectangle(ix + 4.0, iy + 0.5, 2.5, 6.0, accent);
        }
        2 => {
            for k in 0..3 {
                draw_rectangle(ix + k as f32 * 3.5, iy + 0.5, 2.0, 6.0, accent);
            }
        }
        3 => {
            for k in 0..4 {
                draw_rectangle(ix + k as f32 * 2.6, iy + 0.5, 1.8, 6.0, accent);
            }
        }
        _ => {
            draw_line(ix + 2.0, iy + 1.0, ix + 8.0, iy + 6.0, 1.4, accent);
            draw_line(ix + 8.0, iy + 1.0, ix + 2.0, iy + 6.0, 1.4, accent);
        }
    }
    label(
        txt,
        (ix + icon_w + 4.0).round(),
        (r.y + (r.h - th) * 0.5).round(),
        sc,
        ink,
    );
}

pub(super) fn draw_map_player_arrow(pos: Vec2, aim: Vec2, large: bool) {
    let aim = aim.normalize_or_zero();
    let fwd = if aim.length_squared() > 0.01 { aim } else { Vec2::X };
    let perp = fwd.perp();
    // Soft translucent field-of-view fan ahead of the player
    let cone_len = if large { 15.0 } else { 11.0 };
    let half_angle = 0.46f32;
    let dir_l = fwd * half_angle.cos() - perp * half_angle.sin();
    let dir_r = fwd * half_angle.cos() + perp * half_angle.sin();
    let cone_col = color_u8!(255, 248, 224, 54);
    let cone_clear = color_u8!(255, 248, 224, 0);
    draw_mesh(&Mesh {
        vertices: vec![
            Vertex::new(pos.x, pos.y, 0.0, 0.0, 0.0, cone_col),
            Vertex::new(pos.x + dir_l.x * cone_len, pos.y + dir_l.y * cone_len, 0.0, 1.0, 0.0, cone_clear),
            Vertex::new(pos.x + fwd.x * cone_len * 1.06, pos.y + fwd.y * cone_len * 1.06, 0.0, 1.0, 0.5, cone_clear),
            Vertex::new(pos.x + dir_r.x * cone_len, pos.y + dir_r.y * cone_len, 0.0, 1.0, 1.0, cone_clear),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        texture: None,
    });
    // Sleek concave tactical chevron arrow pointing along aim direction
    let s = if large { 1.15 } else { 0.92 };
    let draw_chevron = |scale: f32, col: Color| {
        let tip = pos + fwd * (5.2 * scale);
        let wing_l = pos - fwd * (3.1 * scale) - perp * (3.3 * scale);
        let wing_r = pos - fwd * (3.1 * scale) + perp * (3.3 * scale);
        let notch = pos - fwd * (1.0 * scale);
        draw_triangle(tip, wing_l, notch, col);
        draw_triangle(tip, notch, wing_r, col);
    };
    draw_chevron(s * 1.28, color_u8!(10, 14, 20, 245));
    draw_chevron(s, color_u8!(255, 252, 242, 255));
    draw_circle(pos.x + fwd.x * 0.6 * s, pos.y + fwd.y * 0.6 * s, 1.1 * s, ACCENT_GOLD);
}

#[allow(clippy::too_many_arguments)]
fn draw_tactical_map_layer(
    game: &Game,
    b: &Battle,
    setup: crate::editor::Setup,
    origin: Vec2,
    extent: f32,
    reveal_teammates: bool,
    ignore_fog: bool,
    minimap_cache: &mut MinimapCache,
    lang: Language,
    draw_marks: bool,
    large_icons: bool,
) {
    let world_size = b.board.size();
    let active_fog = if ignore_fog || game.dev_overlay.disable_player_fog || matches!(game.phase, Phase::Won | Phase::Lost) {
        None
    } else {
        game.fog.as_ref()
    };
    minimap_cache.draw_terrain(game, b, origin, extent, ignore_fog, large_icons, lang);
    if draw_marks {
        atlas::marks(b, origin, extent, None);
    }
    survival::circles(b, Some((origin, extent)));
    air::map(b,origin,extent,large_icons);
    let human = setup.human();
    let observer = if ignore_fog {
        None
    } else if game.has_live_player() {
        human
    } else {
        b.observed().map(|(i, _)| i)
    };
    let viewer_team = observer.map(|i| b.team_of(i));
    for z in &b.zones {
        let zp = (origin + z.pos * extent / world_size).round();
        let zr = (z.radius * extent / world_size).max(2.5);
        let zc = match z.owner {
            Some(t) if !z.contested => crate::editor::team_color(t),
            _ if z.contested => GOLD,
            _ => MUTED,
        };
        draw_circle(zp.x, zp.y, zr, Color { a: 0.25, ..zc });
        draw_circle_lines(zp.x, zp.y, zr, 1.0, zc);
    }
    for cr in &b.crates {
        let visible = if let Some(fog) = active_fog {
            fog.can_see_point(&b.board, cr.pos)
        } else {
            !game.has_live_player() || b.board.visible(game.player.pos, cr.pos)
        };
        if visible {
            let cp = (origin + cr.pos * extent / world_size).round();
            rect(cp.x - 1., cp.y - 1., 3., 3., GOLD);
        }
    }
    for sc in &b.grenades.smokes {
        let p = (origin + sc.pos * extent / world_size).round();
        let rad = (sc.current_radius() * extent / world_size).max(2.0);
        if active_fog.is_none_or(|f| f.can_see_wall_only(&b.board, sc.pos)) {
            draw_circle(p.x, p.y, rad, color_u8!(170, 185, 196, 150));
        }
    }
    for fz in &b.grenades.fires {
        let p = (origin + fz.origin * extent / world_size).round();
        if active_fog.is_none_or(|f| f.can_see_point(&b.board, fz.origin)) {
            diamond(p.x, p.y, 1, color_u8!(255, 128, 42, 235));
        }
    }
    if let Some(vt) = viewer_team {
        for m in &b.team_chat_log {
            if m.team == vt
                && b.time - m.time <= TEAM_MSG_HUD_TTL
                && let Some(pos) = m.packet.pos
            {
                let pp = (origin + pos * extent / world_size).round();
                let col = ping_signal_color(m.packet.signal, crate::editor::team_color(vt));
                let pulse = 2.5 + ((game.time * 8.0).sin() * 0.5 + 0.5) * 2.0;
                let alpha = (1.0 - (b.time - m.time) / TEAM_MSG_HUD_TTL).clamp(0.25, 1.0);
                draw_circle_lines(pp.x, pp.y, pulse, 1.0, Color { a: alpha, ..col });
                rect(pp.x - 1., pp.y - 1., 2., 2., Color { a: alpha, ..col });
            }
        }
    }
    for (i, slot) in b.fighters.iter().enumerate() {
        let Some(f) = slot.as_ref().filter(|f| f.hp > 0.) else {
            continue;
        };
        let is_ally =
            viewer_team.is_some_and(|vt| b.team_of(i) == vt && b.has_multi_member_teams());
        if !b.rules.battle().enemy_radar && Some(i) != observer && !is_ally {
            continue;
        }
        if observer.is_some_and(|v| b.hidden_from(v, i)) {
            continue;
        }
        let visible = Some(i) == observer
            || (reveal_teammates && is_ally)
            || if let Some(fog) = active_fog {
                fog.can_see_point(&b.board, f.pos)
            } else {
                !game.has_live_player() || b.board.visible(game.player.pos, f.pos)
            };
        if !visible {
            continue;
        }
        let pos = origin + f.pos * extent / world_size;
        let color = fighter_accent(b, i);
        if Some(i) == observer {
            let aim = if Some(i) == human && game.has_live_player() {
                game.player.aim
            } else {
                f.facing
            };
            draw_map_player_arrow(pos, aim, large_icons);
        } else {
            let r = if large_icons { 2.5 } else { 1.9 };
            draw_circle(pos.x, pos.y, r + 1.0, color_u8!(10, 14, 20, 235));
            draw_circle(pos.x, pos.y, r, color);
            draw_circle(pos.x - 0.3, pos.y - 0.3, r * 0.38, color_u8!(255, 255, 255, 190));
        }
    }
}

/// Shared unified centered full-screen map frame across Survival, Custom, and Training Base.
pub(super) fn draw_unified_map_frame(title: &str, meta: &str) {
    rect(0.0, 0.0, WIDTH, HEIGHT, BG_SCRIM);
    let card = atlas::CARD;
    draw_flat_panel(card, SURFACE_1, BORDER_SUBTLE);
    label(title, atlas::FIELD.x, card.y + 4.5, 0.78, ACCENT_GOLD);
    let mw = width(meta, 0.58);
    label(
        meta,
        atlas::FIELD.right() - mw,
        card.y + 6.0,
        0.58,
        TEXT_SECONDARY,
    );
    let r = atlas::FIELD;
    let frame = Rect::new(r.x - 1.0, r.y - 1.0, r.w + 2.0, r.h + 2.0);
    draw_flat_panel(frame, SURFACE_0, BORDER_SUBTLE);
}

fn deployment_map(
    game: &Game,
    b: &Battle,
    setup: crate::editor::Setup,
    lang: Language,
    free_cam: bool,
    minimap_cache: &mut MinimapCache,
    pointer: Vec2,
) {
    let title = if b.rules.battle().elimination {
        survey_title(b,lang)
    } else if b.facility.is_some() {
        lang.text("Training Base", "综合训练基地")
    } else if let Some(ruin) = crate::editor::ruins::Ruin::identify(&b.board) {
        match (ruin, lang) {
            (crate::editor::ruins::Ruin::Kiln, Language::English) => "Ash Kiln",
            (crate::editor::ruins::Ruin::Court, Language::English) => "Lantern Court",
            (crate::editor::ruins::Ruin::Bridge, Language::English) => "Broken Bridge",
            (crate::editor::ruins::Ruin::Moon, Language::English) => "Moon Dock",
            (crate::editor::ruins::Ruin::Frost, Language::English)=>"Frost Lake",
            (crate::editor::ruins::Ruin::Archipelago, Language::English) => "Azure Archipelago",
            (crate::editor::ruins::Ruin::Delta, Language::English) => "Mist Valley",
            (r, Language::SimplifiedChinese) => r.title(),
        }
    } else {
        lang.text("Tactical Map", "全图战术地图")
    };
    let meta = if let Some(surv) = &b.survival {
        let z = surv.zone(b.time);
        let secs = z.seconds.ceil().max(0.0) as u32;
        match lang {
            Language::English => format!("P{} · {:02}:{:02}", z.stage, secs / 60, secs % 60),
            Language::SimplifiedChinese => format!("阶段{} · {:02}:{:02}", z.stage, secs / 60, secs % 60),
        }
    } else {
        let side = b.board.side();
        format!("{side}x{side}")
    };
    draw_unified_map_frame(title, &meta);
    survival::debug_button(b, lang);

    let r = atlas::FIELD;
    let frame = Rect::new(r.x - 1.0, r.y - 1.0, r.w + 2.0, r.h + 2.0);
    atlas::clip(Some(r));
    let a = atlas::bounds(r);
    let origin = a.point();
    let extent = a.w;
    draw_tactical_map_layer(
        game,
        b,
        setup,
        origin,
        extent,
        true,
        free_cam,
        minimap_cache,
        lang,
        true,
        true,
    );
    survival::routes(b, origin, extent, true);
    atlas::clip(None);
    fleet::timetable::show(b, game.camera_subject(), pointer, a, lang);
    draw_hairline_rect(frame, BORDER_SUBTLE);
    atlas::legend(r.x, 246.5, lang);
}

pub(super) fn local_minimap_window(side: usize, focus_pos: Vec2, mini_rect: Rect) -> (Vec2, f32) {
    let s = (side as f32).max(1.0);
    let view_tiles = s.min(if s >= 200.0 {
        96.0
    } else if s >= 80.0 {
        56.0
    } else {
        28.0
    });
    let zoom = (s / view_tiles).max(1.0);
    let full_extent = mini_rect.w * zoom;
    let world_size = s * crate::editor::board::TILE;
    let frac = (focus_pos / world_size.max(1.0)).clamp(Vec2::ZERO, Vec2::ONE);
    let ox = (mini_rect.x + mini_rect.w * 0.5 - frac.x * full_extent)
        .clamp(mini_rect.right() - full_extent, mini_rect.x);
    let oy = (mini_rect.y + mini_rect.h * 0.5 - frac.y * full_extent)
        .clamp(mini_rect.bottom() - full_extent, mini_rect.y);
    (vec2(ox, oy), full_extent)
}

fn draw_minimap(
    game: &Game,
    b: &Battle,
    setup: crate::editor::Setup,
    ignore_fog: bool,
    minimap_cache: &mut MinimapCache,
    lang: Language,
) {
    let mini_rect = Rect::new(2.0, 2.0, 62.0, 62.0);
    let frame = Rect::new(mini_rect.x - 1.0, mini_rect.y - 1.0, mini_rect.w + 2.0, mini_rect.h + 2.0);
    draw_flat_panel(frame, SURFACE_1, BORDER_SUBTLE);
    let observer = if ignore_fog {
        None
    } else if game.has_live_player() {
        setup.human()
    } else {
        b.observed().map(|(i, _)| i)
    };
    let focus_pos = observer
        .and_then(|i| b.fighters.get(i).and_then(|s| s.as_ref()))
        .filter(|f| f.hp > 0.)
        .map(|f| f.pos)
        .unwrap_or_else(|| game.camera_subject());
    let (origin, full_extent) = local_minimap_window(b.board.side(), focus_pos, mini_rect);
    atlas::clip(Some(mini_rect));
    draw_tactical_map_layer(
        game,
        b,
        setup,
        origin,
        full_extent,
        true,
        ignore_fog,
        minimap_cache,
        lang,
        false,
        false,
    );
    atlas::clip(None);
    atlas::marks_in_clip(b, origin, full_extent, Some(mini_rect), None);
    draw_hairline_rect(frame, BORDER_SUBTLE);
}

fn ping_signal_color(sig: TeamSignal, team_col: Color) -> Color {
    match sig {
        TeamSignal::EnemySpotted => CORAL,
        TeamSignal::FocusTarget => color_u8!(255, 84, 58, 255),
        TeamSignal::NeedBackup | TeamSignal::Regroup => GOLD,
        TeamSignal::AssignFlank => AQUA,
        TeamSignal::AssignSuppress => color_u8!(255, 168, 72, 255),
        TeamSignal::PushZone => color_u8!(108, 224, 152, 255),
        TeamSignal::AssignLoot | TeamSignal::LootDrop => color_u8!(255, 222, 108, 255),
        TeamSignal::AckOrder => AQUA,
        TeamSignal::DeclineOrder => CORAL,
        TeamSignal::Custom(_) => team_col,
    }
}

fn ping_signal_short_label(sig: TeamSignal, lang: Language) -> &'static str {
    match sig {
        TeamSignal::EnemySpotted => lang.text("ENEMY", "发现敌人"),
        TeamSignal::FocusTarget => lang.text("FOCUS!", "集火目标"),
        TeamSignal::NeedBackup => lang.text("BACKUP", "请求支援"),
        TeamSignal::Regroup => lang.text("REGROUP", "集合靠拢"),
        TeamSignal::AssignFlank => lang.text("FLANK", "侧翼包抄"),
        TeamSignal::AssignSuppress => lang.text("SUPPRESS", "火力压制"),
        TeamSignal::PushZone => lang.text("PUSH", "全员推进"),
        TeamSignal::AssignLoot => lang.text("LOOT", "拾取物资"),
        TeamSignal::LootDrop => lang.text("GEAR", "分享物资"),
        TeamSignal::AckOrder => lang.text("ROGER", "认同指令"),
        TeamSignal::DeclineOrder => lang.text("NEGATIVE", "否决指令"),
        TeamSignal::Custom(_) => lang.text("PING", "战术标记"),
    }
}

fn draw_ping_icon(sig: TeamSignal, center: Vec2, scale: f32, col: Color, alpha: f32) {
    let fg = Color { a: alpha, ..col };
    let ink = Color { a: alpha, ..INK };
    let pass = |offset: Vec2, c: Color| {
        let p = center + offset;
        let s = scale;
        match sig {
            TeamSignal::EnemySpotted => {
                draw_circle_lines(p.x, p.y, 3.6 * s, (1.2 * s).max(1.0), c);
                draw_line(p.x - 5.0 * s, p.y, p.x - 2.0 * s, p.y, s, c);
                draw_line(p.x + 2.0 * s, p.y, p.x + 5.0 * s, p.y, s, c);
                draw_line(p.x, p.y - 5.0 * s, p.x, p.y - 2.0 * s, s, c);
                draw_line(p.x, p.y + 2.0 * s, p.x, p.y + 5.0 * s, s, c);
                draw_rectangle(p.x - s, p.y - s, (2.0 * s).max(1.0), (2.0 * s).max(1.0), c);
            }
            TeamSignal::FocusTarget => {
                // Exclamation danger diamond
                draw_line(p.x, p.y - 4.8 * s, p.x + 4.8 * s, p.y, (1.2 * s).max(1.0), c);
                draw_line(p.x + 4.8 * s, p.y, p.x, p.y + 4.8 * s, (1.2 * s).max(1.0), c);
                draw_line(p.x, p.y + 4.8 * s, p.x - 4.8 * s, p.y, (1.2 * s).max(1.0), c);
                draw_line(p.x - 4.8 * s, p.y, p.x, p.y - 4.8 * s, (1.2 * s).max(1.0), c);
                draw_line(p.x, p.y - 2.6 * s, p.x, p.y + 0.6 * s, (1.4 * s).max(1.0), c);
                draw_rectangle(p.x - 0.8 * s, p.y + 1.8 * s, (1.6 * s).max(1.0), (1.6 * s).max(1.0), c);
            }
            TeamSignal::NeedBackup | TeamSignal::Regroup => {
                draw_rectangle(p.x - 1.2 * s, p.y - 4.0 * s, 2.4 * s, 8.0 * s, c);
                draw_rectangle(p.x - 4.0 * s, p.y - 1.2 * s, 8.0 * s, 2.4 * s, c);
            }
            TeamSignal::AssignFlank => {
                // Bent bypass arrow: bottom-left -> top-right head
                draw_line(p.x - 3.8 * s, p.y + 3.2 * s, p.x - 3.8 * s, p.y - 2.0 * s, (1.4 * s).max(1.0), c);
                draw_line(p.x - 3.8 * s, p.y - 2.0 * s, p.x + 3.2 * s, p.y - 2.0 * s, (1.4 * s).max(1.0), c);
                draw_line(p.x + 1.0 * s, p.y - 4.2 * s, p.x + 3.8 * s, p.y - 2.0 * s, (1.3 * s).max(1.0), c);
                draw_line(p.x + 1.0 * s, p.y + 0.4 * s, p.x + 3.8 * s, p.y - 2.0 * s, (1.3 * s).max(1.0), c);
            }
            TeamSignal::AssignSuppress => {
                // Suppression fire lines
                draw_line(p.x - 3.8 * s, p.y - 3.2 * s, p.x - 3.8 * s, p.y + 3.2 * s, (1.4 * s).max(1.0), c);
                for dy in [-2.6, 0.0, 2.6] {
                    draw_line(p.x - 1.6 * s, p.y + dy * s, p.x + 4.0 * s, p.y + dy * s, (1.2 * s).max(1.0), c);
                }
            }
            TeamSignal::PushZone => {
                // Double forward chevron >>
                for dx in [-2.4, 1.2] {
                    draw_line(p.x + (dx - 1.6) * s, p.y - 3.2 * s, p.x + (dx + 1.6) * s, p.y, (1.3 * s).max(1.0), c);
                    draw_line(p.x + (dx + 1.6) * s, p.y, p.x + (dx - 1.6) * s, p.y + 3.2 * s, (1.3 * s).max(1.0), c);
                }
            }
            TeamSignal::AssignLoot | TeamSignal::LootDrop => {
                // Supply crate with top diamond
                draw_rectangle_lines(p.x - 3.8 * s, p.y - 1.2 * s, 7.6 * s, 5.2 * s, (1.2 * s).max(1.0), c);
                draw_line(p.x - 3.8 * s, p.y + 0.8 * s, p.x + 3.8 * s, p.y + 0.8 * s, s, c);
                draw_triangle(
                    vec2(p.x, p.y - 4.8 * s),
                    vec2(p.x - 2.0 * s, p.y - 2.4 * s),
                    vec2(p.x + 2.0 * s, p.y - 2.4 * s),
                    c,
                );
            }
            TeamSignal::DeclineOrder => {
                // Cross X
                draw_line(p.x - 3.2 * s, p.y - 3.2 * s, p.x + 3.2 * s, p.y + 3.2 * s, (1.4 * s).max(1.0), c);
                draw_line(p.x + 3.2 * s, p.y - 3.2 * s, p.x - 3.2 * s, p.y + 3.2 * s, (1.4 * s).max(1.0), c);
            }
            TeamSignal::AckOrder | TeamSignal::Custom(_) => {
                // Checkmark
                draw_line(p.x - 3.6 * s, p.y + 0.4 * s, p.x - 1.0 * s, p.y + 3.2 * s, (1.4 * s).max(1.0), c);
                draw_line(p.x - 1.0 * s, p.y + 3.2 * s, p.x + 3.8 * s, p.y - 3.0 * s, (1.4 * s).max(1.0), c);
            }
        }
    };
    for off in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
        pass(off * 0.8, ink);
    }
    pass(Vec2::ZERO, fg);
}

fn environment_label(cause: KillCause, lang: Language) -> Option<&'static str> {
    match cause {
        KillCause::Storm => Some(lang.text("Storm", "圈伤")),
        KillCause::Drowning => Some(lang.text("Drowned", "溺水")),
        _ => None,
    }
}

fn draw_kill_cause_icon(
    cause: KillCause,
    weapons: &WeaponSprites,
    center: Vec2,
    alpha: f32,
) {
    let outline = Color { a: alpha, ..INK };
    match cause {
        KillCause::Drowning => {
            let water = Color { a: alpha, ..AQUA };
            for y in [-1., 2.] {
                for x in [-4., 0.] {
                    draw_rectangle(center.x+x, center.y+y, 2., 1., water);
                    draw_rectangle(center.x+x+2., center.y+y-1., 2., 1., water);
                }
            }
        }
        KillCause::Storm => draw_circle_lines(center.x, center.y, 3., 1., CORAL),
        KillCause::Weapon(w) => {
            weapons.draw_silhouette_box(
                w,
                center,
                vec2(17.0, 7.5),
                0.60,
                outline,
                Color { a: alpha, ..IVORY },
            );
        }
        KillCause::Frag => {
            draw_throwable_silhouette_outlined(
                GrenadeKind::Frag,
                center,
                0.58,
                outline,
                Color { a: alpha, ..GOLD },
            );
        }
        KillCause::Incendiary => {
            draw_throwable_silhouette_outlined(
                GrenadeKind::Incendiary,
                center,
                0.58,
                outline,
                Color {
                    a: alpha,
                    ..color_u8!(255, 130, 42, 255)
                },
            );
        }
        KillCause::Melee => {
            let fg = Color { a: alpha, ..IVORY };
            for off in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
                draw_line(center.x - 3.2 + off.x, center.y + 2.8 + off.y, center.x + 3.5 + off.x, center.y - 2.8 + off.y, 1.3, outline);
            }
            draw_line(center.x - 3.2, center.y + 2.8, center.x + 3.5, center.y - 2.8, 1.3, fg);
            draw_line(center.x - 2.4, center.y + 0.4, center.x - 0.4, center.y + 2.4, 1.1, GOLD);
        }
    }
}

pub(crate) fn short_bot_label(raw: &str) -> String {
    if let Some((plat, model)) = raw.split_once('-') {
        let p = match plat.to_ascii_lowercase().as_str() {
            "antigravity" => "agy".to_owned(),
            "workbuddy" | "workbudy" => "wb".to_owned(),
            "dsh" | "deepseekharness" => "dsh".to_owned(),
            "codex" => "codex".to_owned(),
            other => other.to_owned(),
        };
        format!("{p}-{}", model.to_ascii_lowercase())
    } else {
        raw.to_ascii_lowercase()
    }
}

fn team_rep_short_name(b: &Battle, slot: usize, lang: Language) -> String {
    if let Some(name) = b.slot_name(slot) {
        return name.to_owned();
    }
    let Some(f) = b.fighters.get(slot).and_then(|s| s.as_ref()) else {
        return crate::editor::IDS[slot].to_owned();
    };
    match f.slot.role {
        crate::editor::combat::Role::Human => lang.text("you", "你").to_owned(),
        crate::editor::combat::Role::Author(pkg) => short_bot_label(pkg),
        crate::editor::combat::Role::Bot(lv) => match lv {
            crate::editor::combat::Level::Easy => "easy".to_owned(),
            crate::editor::combat::Level::Medium => "med".to_owned(),
            crate::editor::combat::Level::Hard => "hard".to_owned(),
        },
        crate::editor::combat::Role::Empty => "-".to_owned(),
    }
}

fn draw_compact_team_killboard(
    b: &Battle,
    lang: Language,
    box_x: f32,
    top_y: f32,
    max_bottom: f32,
) -> f32 {
    let teams = ranked_teams(b);
    if teams.is_empty() {
        return top_y;
    }
    let header_h = 10.5;
    let avail_h = (max_bottom - top_y - header_h - 2.0).max(16.0);
    let pitch = (avail_h / teams.len().max(1) as f32).clamp(4.6, 6.4);
    let box_w = 90.0;
    let box_h = (header_h + teams.len() as f32 * pitch + 2.0).min(max_bottom - top_y);
    let board_r = Rect::new(box_x, top_y, box_w, box_h);
    let ink = color_u8!(22, 28, 36, 245);
    let amber = color_u8!(176, 114, 14, 250);
    draw_flat_panel(board_r, color_u8!(238, 243, 248, 168), color_u8!(38, 48, 60, 140));

    label(
        lang.text("KILLS", "击杀榜"),
        box_x + 3.5,
        top_y + 1.8,
        0.48,
        amber,
    );
    let cap_txt = if b.rules.play_mode == PlayMode::ControlPoint {
        format!("{}{}", lang.text("T:", "目标 "), combat_balance().cp_target_score)
    } else if b.is_deathmatch() {
        format!("{}{}", lang.text("T:", "目标 "), b.config.target_kills)
    } else {
        format!("{} {}", lang.text("ALIVE", "存活"), b.survivors())
    };
    let cw = width(&cap_txt, 0.42);
    label(&cap_txt, box_x + box_w - cw - 3.5, top_y + 2.2, 0.42, color_u8!(56, 68, 82, 230));
    rect(box_x + 3.0, top_y + 9.8, box_w - 6.0, 1.0, BORDER_SUBTLE);

    let denom = if b.is_deathmatch() {
        b.config.target_kills.max(1) as f32
    } else {
        teams.first().map_or(1, |x| x.kills.max(1)) as f32
    };
    let mut ly = top_y + header_h + 0.5;
    let sc = if pitch >= 5.8 { 0.44 } else { 0.37 };
    for (rank_idx, t) in teams.iter().enumerate() {
        if ly + pitch > box_x * 0.0 + top_y + box_h - 0.5 {
            break;
        }
        let tc = crate::editor::team_color(t.team);
        let rep_slot = t.members.iter().copied().min().unwrap_or(0);
        let rep = team_rep_short_name(b, rep_slot, lang);
        let pcol = platform_accent(&rep);
        let row_r = Rect::new(box_x + 1.5, ly, box_w - 3.0, (pitch - 0.5).max(3.6));

        if rank_idx == 0 {
            draw_hgrad_rect(
                row_r,
                Color::new(1.0, 0.80, 0.44, 0.12),
                Color::new(1.0, 0.80, 0.44, 0.01),
            );
        }
        let prog = (t.kills as f32 / denom).clamp(0.0, 1.0);
        if prog > 0.01 {
            draw_hgrad_rect(
                Rect::new(row_r.x, row_r.y, row_r.w * prog, row_r.h),
                with_alpha(tc, 0.20),
                with_alpha(tc, 0.04),
            );
        }

        let name_tag = match lang {
            Language::English => format!("T{}-{rep}", t.team + 1),
            Language::SimplifiedChinese => format!("{}队-{rep}", t.team + 1),
        };
        let kill_str = format!("{}", t.kills);
        let kw = width(&kill_str, sc + 0.02);
        let name_x = box_x + 9.0;
        let name_max = (box_w - kw - 13.0).max(24.0);
        let ns = (name_max / width(&name_tag, 1.).max(1.)).min(sc);

        rect(box_x + 1.8, ly + 0.4, 1.5, (pitch - 1.2).max(2.6), tc);
        if rank_idx == 0 {
            diamond(box_x + 5.6, ly + pitch * 0.46, 1, GOLD);
        } else {
            draw_circle(box_x + 5.8, ly + pitch * 0.46, 0.95, pcol);
        }
        let nh = crate::pixel_text::height(&name_tag, ns);
        let text_y = ly + (row_r.h - nh) * 0.5;
        label(&name_tag, name_x, text_y, ns, ink);
        label(
            &kill_str,
            box_x + box_w - kw - 3.0,
            text_y,
            sc + 0.02,
            if rank_idx == 0 { amber } else { ink },
        );
        ly += pitch;
    }
    board_r.bottom()
}

#[allow(dead_code)]
fn draw_map_team_killboard(b: &Battle, lang: Language, panel: Rect) {
    let teams = ranked_teams(b);
    draw_flat_panel(panel, SURFACE_1, BORDER_SUBTLE);

    label(
        lang.text("TEAM STANDINGS", "队伍击杀榜"),
        panel.x + 10.0,
        panel.y + 6.5,
        0.82,
        ACCENT_GOLD,
    );
    let summary = if b.rules.play_mode == PlayMode::ControlPoint {
        format!("{}{}", lang.text("SCORE", "目标分 "), combat_balance().cp_target_score)
    } else if b.is_deathmatch() {
        format!("{} {}", lang.text("TARGET", "目标击杀"), b.config.target_kills)
    } else {
        format!("{} {}", teams.len(), lang.text("TEAMS", "支队伍"))
    };
    let sw = width(&summary, 0.62);
    label(
        &summary,
        panel.right() - sw - 10.0,
        panel.y + 8.0,
        0.62,
        TEXT_SECONDARY,
    );
    rect(panel.x + 8.0, panel.y + 18.0, panel.w - 16.0, 1.0, BORDER_SUBTLE);

    let hdr_y = panel.y + 20.5;
    label_shadow(lang.text("TEAM", "队伍"), panel.x + 12.0, hdr_y, 0.56, MUTED);
    if b.is_deathmatch() {
        label_shadow("K/D", panel.right() - 56.0, hdr_y, 0.56, MUTED);
    }
    let khdr = lang.text("KILLS", "击杀");
    label_shadow(
        khdr,
        panel.right() - width(khdr, 0.56) - 10.0,
        hdr_y,
        0.56,
        MUTED,
    );

    if teams.is_empty() {
        return;
    }

    let list_top = panel.y + 30.0;
    let avail_h = (panel.bottom() - list_top - 6.0).max(24.0);
    let pitch = (avail_h / teams.len().max(1) as f32).clamp(6.0, 14.5);
    let denom = if b.is_deathmatch() {
        b.config.target_kills.max(1) as f32
    } else {
        teams.first().map_or(1, |x| x.kills.max(1)) as f32
    };
    let sc = if pitch >= 12.0 {
        0.70
    } else if pitch >= 9.0 {
        0.58
    } else {
        0.48
    };

    for (rank_idx, t) in teams.iter().enumerate() {
        let ry = list_top + rank_idx as f32 * pitch;
        if ry + pitch > panel.bottom() - 3.0 {
            break;
        }
        let tc = crate::editor::team_color(t.team);
        let rep_slot = t.members.iter().copied().min().unwrap_or(0);
        let rep = team_rep_short_name(b, rep_slot, lang);
        let pcol = platform_accent(&rep);
        let row_r = Rect::new(panel.x + 7.0, ry, panel.w - 14.0, (pitch - 1.2).max(4.5));

        if rank_idx == 0 {
            draw_hgrad_rect(
                row_r,
                Color::new(1.0, 0.80, 0.44, 0.14),
                Color::new(1.0, 0.80, 0.44, 0.02),
            );
        } else if rank_idx.is_multiple_of(2) {
            draw_rectangle(row_r.x, row_r.y, row_r.w, row_r.h, color_u8!(14, 21, 32, 145));
        }
        let prog = (t.kills as f32 / denom).clamp(0.0, 1.0);
        if prog > 0.01 {
            draw_hgrad_rect(
                Rect::new(row_r.x, row_r.y, row_r.w * prog, row_r.h),
                with_alpha(tc, 0.20),
                with_alpha(tc, 0.04),
            );
        }

        rect(row_r.x, row_r.y + 0.5, 2.0, (row_r.h - 1.0).max(3.0), tc);
        let rstr = format!("#{}", rank_idx + 1);
        let r_col = if rank_idx == 0 { GOLD } else { MUTED };
        let cy = row_r.center().y;
        label_shadow(
            &rstr,
            row_r.x + 4.5,
            (cy - crate::pixel_text::height(&rstr, sc * 0.92) * 0.5).round(),
            sc * 0.92,
            r_col,
        );
        draw_circle(row_r.x + 21.0, cy, 1.5, pcol);

        let name_tag = if t.members.len() > 1 {
            match lang {
                Language::English => format!("T{}-{rep} ({}P)", t.team + 1, t.members.len()),
                Language::SimplifiedChinese => format!("{}队-{rep} ({}人)", t.team + 1, t.members.len()),
            }
        } else {
            match lang {
                Language::English => format!("T{}-{rep}", t.team + 1),
                Language::SimplifiedChinese => format!("{}队-{rep}", t.team + 1),
            }
        };
        let max_name_w = if b.is_deathmatch() {
            panel.w - 92.0
        } else {
            panel.w - 64.0
        };
        let nsc = (max_name_w / width(&name_tag, 1.0).max(1.0)).min(sc);
        label_shadow(
            &name_tag,
            row_r.x + 25.5,
            (cy - crate::pixel_text::height(&name_tag, nsc) * 0.5).round(),
            nsc,
            tc,
        );

        if b.is_deathmatch() {
            let kd = format!("{}/{}", t.kills, t.deaths);
            label_shadow(
                &kd,
                panel.right() - 56.0,
                (cy - crate::pixel_text::height(&kd, sc * 0.92) * 0.5).round(),
                sc * 0.92,
                MUTED,
            );
        }

        let kstr = format!("{}", t.kills);
        let kw = width(&kstr, sc + 0.04);
        label_shadow(
            &kstr,
            panel.right() - kw - 10.0,
            (cy - crate::pixel_text::height(&kstr, sc + 0.04) * 0.5).round(),
            sc + 0.04,
            if rank_idx == 0 { GOLD } else { IVORY },
        );
    }
}

fn draw_kill_feed(b: &Battle, map: Map, weapons: &WeaponSprites, language: Language) {
    let mut y = 4.0;
    let name = |k: usize| {
        if matches!(map, Map::Skirmish(setup) if setup.human() == Some(k)) {
            language.text("You", "你").to_owned()
        } else {
            fighter_display_name(b, k, language)
        }
    };
    let text_scale = 0.50;
    for ev in b.kill_feed.iter().rev().take(4) {
        let age = b.time - ev.time;
        if age >= 4.5 {
            continue;
        }
        let opacity = ((4.5 - age) / 0.85).clamp(0.0, 1.0);
        let killer_str = environment_label(ev.cause, language).map(str::to_owned).unwrap_or_else(|| name(ev.killer));
        let victim_str = name(ev.victim);
        let kw = width(&killer_str, text_scale);
        let vw = width(&victim_str, text_scale);
        let icon_w = match ev.cause {
            KillCause::Weapon(_) => 17.0,
            _ => 10.0,
        };
        let gap = 3.0;
        let row_h = 10.0;
        let total_w = (kw + gap + icon_w + gap + vw).min(220.0);
        let start_x = (WIDTH - 5.0 - total_w).round();

        let human_slot = match map {
            Map::Skirmish(setup) => setup.human(),
            _ => None,
        };
        let enemy_bright = color_u8!(244, 134, 134, 255);
        let kc = Color {
            a: opacity,
            ..if ev.cause.environmental() {
                TEXT_SECONDARY
            } else if human_slot == Some(ev.killer) {
                ACCENT_GOLD
            } else {
                enemy_bright
            }
        };
        let vc = Color {
            a: opacity,
            ..if human_slot == Some(ev.victim) {
                ACCENT_GOLD
            } else {
                enemy_bright
            }
        };
        let kh = crate::pixel_text::height(&killer_str, text_scale);
        let vh = crate::pixel_text::height(&victim_str, text_scale);
        let kx = start_x;
        let ix = kx + kw + gap + icon_w * 0.5;
        let vx = kx + kw + gap + icon_w + gap;

        outlined_label(
            &killer_str,
            kx,
            (y + (row_h - kh) * 0.5).round(),
            text_scale,
            kc,
        );
        draw_kill_cause_icon(
            ev.cause,
            weapons,
            vec2(ix, y + row_h * 0.5),
            opacity,
        );
        outlined_label(
            &victim_str,
            vx,
            (y + (row_h - vh) * 0.5).round(),
            text_scale,
            vc,
        );
        y += row_h + 1.0;
    }
}

fn draw_team_pings_hud(
    game: &Game,
    b: &Battle,
    setup: crate::editor::Setup,
    world_view: MapView,
    _lang: Language,
) {
    let viewer = if game.has_live_player() {
        setup.human()
    } else {
        b.observed().map(|(i, _)| i)
    };
    let Some(viewer_idx) = viewer else {
        return;
    };
    let vt = b.team_of(viewer_idx);
    let viewer_pos = if game.has_live_player() {
        game.player.pos
    } else if let Some(f) = b.fighters[viewer_idx].as_ref() {
        f.pos
    } else {
        return;
    };
    let team_col = crate::editor::team_color(vt);
    let screen_center = vec2(WIDTH * 0.5, HEIGHT * 0.5);
    let on_screen_bounds = Rect::new(12.0, 12.0, WIDTH - 24.0, HEIGHT - 24.0);

    for m in &b.team_chat_log {
        if m.team != vt {
            continue;
        }
        let age = b.time - m.time;
        if age < 0.0 || age > TEAM_MSG_HUD_TTL {
            continue;
        }
        let Some(world_pos) = m.packet.pos else {
            continue;
        };
        let fade = ((TEAM_MSG_HUD_TTL - age) / 1.0).clamp(0.0, 1.0);
        let col = ping_signal_color(m.packet.signal, team_col);
        let flash = if age < 2.2 {
            ((game.time * 12.0).sin() * 0.5 + 0.5) * 0.75 + 0.25
        } else {
            ((game.time * 4.5).sin() * 0.5 + 0.5) * 0.35 + 0.65
        };
        let sp = world_view.screen_at(world_pos);
        let meters = (world_pos.distance(viewer_pos) / 16.0).round() as i32;
        let dist_txt = format!("{meters}m");

        if on_screen_bounds.contains(sp) {
            let wave = (game.time * 3.0 + m.time).fract();
            let ring_r = 5.0 + wave * 7.5;
            draw_circle_lines(
                sp.x,
                sp.y,
                ring_r,
                1.1,
                Color {
                    a: fade * (1.0 - wave) * flash,
                    ..col
                },
            );
            draw_circle(
                sp.x,
                sp.y,
                5.0,
                Color::new(0.04, 0.06, 0.10, 0.76 * fade),
            );
            draw_circle_lines(
                sp.x,
                sp.y,
                5.0,
                1.0,
                Color {
                    a: fade * flash,
                    ..col
                },
            );
            draw_ping_icon(m.packet.signal, sp, 0.62, col, fade);
            let dw = width(&dist_txt, 0.42);
            outlined_label(
                &dist_txt,
                (sp.x - dw * 0.5).round(),
                (sp.y + 6.0).min(HEIGHT - 7.0),
                0.42,
                Color { a: fade, ..IVORY },
            );
        } else {
            let dir = (sp - screen_center).normalize_or_zero();
            if dir == Vec2::ZERO {
                continue;
            }
            let margin = 13.0;
            let tx = if dir.x > 0.001 {
                (WIDTH - margin - screen_center.x) / dir.x
            } else if dir.x < -0.001 {
                (margin - screen_center.x) / dir.x
            } else {
                f32::INFINITY
            };
            let ty = if dir.y > 0.001 {
                (HEIGHT - margin - screen_center.y) / dir.y
            } else if dir.y < -0.001 {
                (margin - screen_center.y) / dir.y
            } else {
                f32::INFINITY
            };
            let mut edge = screen_center + dir * tx.min(ty);
            if edge.x < 72.0 && edge.y < 72.0 {
                if edge.x >= edge.y {
                    edge.x = 72.0;
                } else {
                    edge.y = 72.0;
                }
            }
            let perp = vec2(-dir.y, dir.x);
            let tip = edge + dir * 7.8;
            let base = edge + dir * 4.8;
            draw_triangle(
                tip,
                base + perp * 2.8,
                base - perp * 2.8,
                Color {
                    a: fade * flash,
                    ..col
                },
            );
            draw_circle(
                edge.x,
                edge.y,
                5.2,
                Color::new(0.04, 0.06, 0.10, 0.84 * fade),
            );
            draw_circle_lines(
                edge.x,
                edge.y,
                5.2,
                1.1,
                Color {
                    a: fade * flash,
                    ..col
                },
            );
            draw_ping_icon(m.packet.signal, edge, 0.62, col, fade);
            let dw = width(&dist_txt, 0.42);
            let dpos = edge - dir * 8.8;
            outlined_label(
                &dist_txt,
                (dpos.x - dw * 0.5).clamp(4.0, WIDTH - dw - 4.0).round(),
                (dpos.y - 2.5).clamp(4.0, HEIGHT - 8.0).round(),
                0.42,
                Color { a: fade, ..IVORY },
            );
        }
    }
}

fn draw_ping_notifications(
    game: &Game,
    b: &Battle,
    setup: crate::editor::Setup,
    lang: Language,
) {
    let viewer = if game.has_live_player() {
        setup.human()
    } else {
        b.observed().map(|(i, _)| i)
    };
    let Some(vt) = viewer.map(|i| b.team_of(i)) else {
        return;
    };
    let team_col = crate::editor::team_color(vt);
    // Positioned at x=68, y=18 stacking downward so bottom-left teammate bars are 100% clear.
    let mut ty = 18.0;
    let scale = 0.48;
    for m in b
        .team_chat_log
        .iter()
        .rev()
        .filter(|m| m.team == vt && b.time - m.time <= TEAM_MSG_HUD_TTL)
        .take(3)
    {
        let age = b.time - m.time;
        let alpha = ((TEAM_MSG_HUD_TTL - age) / 0.85).clamp(0.0, 1.0);
        let col = ping_signal_color(m.packet.signal, team_col);
        let sig_txt = ping_signal_short_label(m.packet.signal, lang);
        let msg = if setup.human() == Some(m.sender) {
            match lang {
                Language::English => format!("You: {sig_txt}"),
                Language::SimplifiedChinese => format!("你: {sig_txt}"),
            }
        } else {
            let who = fighter_display_name(b, m.sender, lang);
            match (m.packet.signal, lang) {
                (TeamSignal::AckOrder, Language::English) => format!("{who} agreed"),
                (TeamSignal::AckOrder, Language::SimplifiedChinese) => {
                    format!("队友 {who} 认同了指令")
                }
                (TeamSignal::DeclineOrder, Language::English) => format!("{who} declined"),
                (TeamSignal::DeclineOrder, Language::SimplifiedChinese) => {
                    format!("队友 {who} 否决了指令")
                }
                (_, Language::English) => format!("{who}: {sig_txt}"),
                (_, Language::SimplifiedChinese) => format!("队友 {who}: {sig_txt}"),
            }
        };
        let th = crate::pixel_text::height(&msg, scale);
        let tw = width(&msg, scale);
        let card_h = 9.5;
        let card_w = (16.0 + tw).min(200.0);
        let card_x = 68.0;
        let highlight = if age < 0.65 { 0.14 * (1.0 - age / 0.65) } else { 0.0 };
        rect(
            card_x,
            ty,
            card_w,
            card_h,
            Color::new(0.04 + highlight, 0.06 + highlight * 0.7, 0.10, 0.68 * alpha),
        );
        rect(card_x, ty, 1.5, card_h, Color { a: alpha, ..col });
        draw_ping_icon(
            m.packet.signal,
            vec2(card_x + 6.5, ty + card_h * 0.5),
            0.54,
            col,
            alpha,
        );
        outlined_label(
            &msg,
            card_x + 12.0,
            (ty + (card_h - th) * 0.5).round(),
            scale,
            Color { a: alpha, ..IVORY },
        );
        ty += card_h + 1.5;
    }
}

fn draw_ping_wheel(ping_wheel: &PingWheelUi, pointer: Vec2, lang: Language) {
    let c = ping_wheel_center(ping_wheel.origin_screen);
    let r_out = 44.0;
    let r_in = 12.0;
    draw_circle(c.x, c.y, r_out, color_u8!(13, 17, 23, 218));
    if let Some(sel) = ping_wheel.hovered_sector {
        let sig = PING_WHEEL_SECTORS[sel];
        let col = ping_signal_color(sig, AQUA);
        let fill = Color { a: 0.34, ..col };
        let start_deg = -90.0 + sel as f32 * 60.0 - 30.0;
        let steps = 6;
        for s in 0..steps {
            let a0 = (start_deg + s as f32 * 60.0 / steps as f32).to_radians();
            let a1 = (start_deg + (s + 1) as f32 * 60.0 / steps as f32).to_radians();
            let u0 = vec2(a0.cos(), a0.sin());
            let u1 = vec2(a1.cos(), a1.sin());
            draw_triangle(c + u0 * r_in, c + u0 * r_out, c + u1 * r_out, fill);
            draw_triangle(c + u0 * r_in, c + u1 * r_out, c + u1 * r_in, fill);
            draw_line(
                c.x + u0.x * r_out,
                c.y + u0.y * r_out,
                c.x + u1.x * r_out,
                c.y + u1.y * r_out,
                1.6,
                col,
            );
        }
    }
    draw_circle_lines(c.x, c.y, r_out, 1.0, BORDER_SUBTLE);
    for i in 0..6 {
        let div_ang = (-90.0 + i as f32 * 60.0 - 30.0).to_radians();
        let u = vec2(div_ang.cos(), div_ang.sin());
        draw_line(
            c.x + u.x * r_in,
            c.y + u.y * r_in,
            c.x + u.x * r_out,
            c.y + u.y * r_out,
            1.0,
            BORDER_SUBTLE,
        );
    }
    draw_circle(c.x, c.y, r_in, SURFACE_1);
    draw_circle_lines(c.x, c.y, r_in, 1.0, ACCENT_GOLD);

    for (i, &sig) in PING_WHEEL_SECTORS.iter().enumerate() {
        let hovered = ping_wheel.hovered_sector == Some(i);
        let mid_ang = (-90.0 + i as f32 * 60.0).to_radians();
        let dir = vec2(mid_ang.cos(), mid_ang.sin());
        let icon_pos = c + dir * 28.0;
        let col = ping_signal_color(sig, AQUA);
        draw_ping_icon(sig, icon_pos - Vec2::Y * 2.5, if hovered { 1.05 } else { 0.85 }, col, 1.0);
        let lbl = ping_signal_short_label(sig, lang);
        let lscale = 0.48;
        let lw = width(lbl, lscale);
        outlined_label(
            lbl,
            (icon_pos.x - lw * 0.5).round(),
            (icon_pos.y + 4.5).round(),
            lscale,
            if hovered { IVORY } else { MUTED },
        );
    }

    let center_txt = match ping_wheel.hovered_sector {
        Some(idx) => ping_signal_short_label(PING_WHEEL_SECTORS[idx], lang),
        None => lang.text("CANCEL", "取消"),
    };
    let cscale = 0.46;
    let cw = width(center_txt, cscale);
    let ch = crate::pixel_text::height(center_txt, cscale);
    outlined_label(
        center_txt,
        (c.x - cw * 0.5).round(),
        (c.y - ch * 0.5).round(),
        cscale,
        if ping_wheel.hovered_sector.is_some() { GOLD } else { MUTED },
    );
    let ptr_clamped = c + (pointer - c).clamp_length_max(r_out - 4.0);
    draw_line(c.x, c.y, ptr_clamped.x, ptr_clamped.y, 1.0, color_u8!(255, 255, 255, 110));
    draw_circle(ptr_clamped.x, ptr_clamped.y, 1.8, GOLD);
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ResultScreenState {
    pub selected_team: Option<u8>,
    pub team_scroll: usize,
    pub member_scroll: usize,
}

pub const EDIT_DEPLOYMENT: Rect = Rect::new(106., 231., 126., 20.);
pub const REMATCH: Rect = Rect::new(248., 231., 126., 20.);

const RESULT_LEFT_PANEL: Rect = Rect::new(24., 50., 204., 176.);
const RESULT_RIGHT_PANEL: Rect = Rect::new(234., 50., 222., 176.);
const RESULT_TEAM_ROWS: usize = 8;
const RESULT_MEMBER_ROWS: usize = 8;

fn result_team_row_rect(vis_idx: usize) -> Rect {
    Rect::new(26., 65. + vis_idx as f32 * 18.5, 200., 17.0)
}

mod air;
pub mod survival;
const RESPAWN_CONFIRM_BTN: Rect = Rect::new(150.0, 218.0, 180.0, 24.0);
const DEPLOY_CONFIRM_BTN: Rect = Rect::new(14.0, 232.0, 236.0, 24.0);
const SPAWN_MAP_ORIGIN: Vec2 = Vec2::new(268.0, 42.0);
const SPAWN_MAP_EXTENT: f32 = 192.0;

pub fn respawn_confirm_hit(b: &Battle, pointer: Vec2) -> bool {
    if b.rules.battle().elimination {
        return survival::confirm_double(b, pointer);
    }
    if b.rules.play_mode == PlayMode::ControlPoint {
        RESPAWN_CONFIRM_BTN.contains(pointer)
    } else {
        DEPLOY_CONFIRM_BTN.contains(pointer)
    }
}

fn respawn_card_rect(index: usize, _count: usize) -> Rect {
    let cols = 3usize;
    let w = 76.0;
    let h = 23.0;
    let gap_x = 4.0;
    let gap_y = 3.0;
    let row = index / cols;
    let col = index % cols;
    Rect::new(
        14.0 + col as f32 * (w + gap_x),
        43.0 + row as f32 * (h + gap_y),
        w,
        h,
    )
}

fn respawn_throw_rect(index: usize) -> Rect {
    let w = 76.0;
    let h = 18.0;
    let gap = 4.0;
    Rect::new(14.0 + index as f32 * (w + gap), 160.0, w, h)
}

pub fn respawn_spawn_hit(b: &Battle, pointer: Vec2) -> Option<SpawnChoice> {
    if b.rules.battle().elimination {
        return survival::point(b, pointer);
    }
    let world_size = b.board.size();
    let to_map = |world: Vec2| SPAWN_MAP_ORIGIN + world * SPAWN_MAP_EXTENT / world_size;
    if !b.is_prep_phase()
        && let Some(hi) = b
            .fighters
            .iter()
            .position(|f| f.as_ref().is_some_and(|hf| hf.slot.role == crate::editor::combat::Role::Human))
    {
        for (j, slot) in b.fighters.iter().enumerate() {
            if j == hi || !b.same_team(hi, j) {
                continue;
            }
            let Some(af) = slot.as_ref().filter(|f| f.hp > 0.0) else {
                continue;
            };
            if !b.is_ally_in_combat(j) && to_map(af.pos).distance(pointer) <= 9.0 {
                return Some(SpawnChoice::Ally(j));
            }
        }
    }
    for (idx, &tile) in b.spawn_points.iter().enumerate() {
        let p = to_map(crate::editor::board::center(tile));
        if p.distance(pointer) <= 9.0 {
            return Some(SpawnChoice::Point(idx));
        }
    }
    None
}

pub fn respawn_picker_hit(pointer: Vec2) -> Option<WeaponKind> {
    let list = crate::editor::combat::skirmish_weapons();
    let count = list.len().min(12);
    for (i, &kind) in list.iter().take(12).enumerate() {
        if respawn_card_rect(i, count).contains(pointer) {
            return Some(kind);
        }
    }
    None
}

pub fn respawn_throwable_hit(pointer: Vec2) -> Option<GrenadeKind> {
    for (i, &kind) in GrenadeKind::ALL.iter().enumerate() {
        if respawn_throw_rect(i).contains(pointer) {
            return Some(kind);
        }
    }
    None
}

fn shop_weapon_rect(index: usize) -> Rect {
    let cols = 6usize;
    let w = 64.0;
    let h = 32.0;
    let gap = 4.0;
    let total_w = cols as f32 * w + (cols - 1) as f32 * gap;
    let start_x = ((WIDTH - total_w) * 0.5).round();
    let row = index / cols;
    let col = index % cols;
    Rect::new(
        start_x + col as f32 * (w + gap),
        66.0 + row as f32 * (h + gap),
        w,
        h,
    )
}

fn shop_gear_rect(col: usize) -> Rect {
    let w = 57.0;
    let h = 38.0;
    let gap = 3.0;
    let total_w = 7.0 * w + 6.0 * gap;
    let start_x = ((WIDTH - total_w) * 0.5).round();
    Rect::new(start_x + col as f32 * (w + gap), 148.0, w, h)
}

pub fn shop_picker_hit(pointer: Vec2) -> Option<ShopItem> {
    let list = crate::editor::combat::skirmish_weapons();
    for (i, &kind) in list.iter().take(12).enumerate() {
        if shop_weapon_rect(i).contains(pointer) {
            return Some(ShopItem::Weapon(kind));
        }
    }
    for (i, &lv) in ArmorLevel::ALL_VESTS.iter().enumerate() {
        if shop_gear_rect(i).contains(pointer) {
            return Some(ShopItem::Armor(lv));
        }
    }
    for (i, &g) in GrenadeKind::ALL.iter().enumerate() {
        if shop_gear_rect(3 + i).contains(pointer) {
            return Some(ShopItem::Throwable(g));
        }
    }
    if shop_gear_rect(6).contains(pointer) {
        return Some(ShopItem::Ammo);
    }
    None
}

fn grenade_label(kind: GrenadeKind, lang: Language) -> &'static str {
    match kind {
        GrenadeKind::Frag => lang.text("Frag", "手雷"),
        GrenadeKind::Smoke => lang.text("Smoke", "烟雾弹"),
        GrenadeKind::Incendiary => lang.text("Incendiary", "火焰弹"),
    }
}

fn draw_respawn_confirm_button(
    r: Rect,
    remaining: f32,
    prep_phase: bool,
    human_prep_ready: bool,
    ready_counts: (usize, usize),
    ally_combat_blocked: bool,
    lang: Language,
    pointer: Vec2,
) {
    let locked = (!prep_phase && remaining > 0.0) || ally_combat_blocked;
    let hover = !locked && !human_prep_ready && r.contains(pointer);
    let fill = if locked {
        SURFACE_0
    } else if prep_phase && human_prep_ready {
        SURFACE_2
    } else if hover {
        ACCENT_GOLD_HI
    } else {
        ACCENT_GOLD
    };
    let border = if ally_combat_blocked {
        SEMANTIC_DANGER
    } else if prep_phase && human_prep_ready {
        ACCENT_GOLD
    } else if locked {
        BORDER_SUBTLE
    } else {
        ACCENT_GOLD
    };
    draw_flat_panel(r, fill, border);
    let txt = if ally_combat_blocked {
        lang.text("ALLY IN COMBAT - PICK OTHER", "队友正在交战 · 请重选出生点")
            .to_owned()
    } else if prep_phase {
        let (rdy, tot) = ready_counts;
        if human_prep_ready {
            match lang {
                Language::English => format!("READY ({rdy}/{tot}) · WAITING ({remaining:.0}s)"),
                Language::SimplifiedChinese => {
                    format!("已准备 ({rdy}/{tot}) · 等待其他玩家 ({remaining:.0}s)")
                }
            }
        } else {
            match lang {
                Language::English => format!("READY & DEPLOY ({remaining:.0}s) [ENTER]"),
                Language::SimplifiedChinese => format!("准备开始 ({remaining:.0}s) [回车]"),
            }
        }
    } else if remaining > 0.0 {
        match lang {
            Language::English => format!("RESPAWN IN {remaining:.1}s"),
            Language::SimplifiedChinese => format!("等待复活 ({remaining:.1}s)"),
        }
    } else {
        lang.text("RESPAWN [ENTER]", "确认复活 [回车]").to_owned()
    };
    let s = ((r.w - 12.) / width(&txt, 1.).max(1.)).min(0.92);
    let tw = width(&txt, s);
    let th = crate::pixel_text::height(&txt, s);
    label(
        &txt,
        r.x + (r.w - tw) * 0.5,
        r.center().y - th * 0.5,
        s,
        if locked {
            TEXT_DISABLED
        } else if prep_phase && human_prep_ready {
            ACCENT_GOLD
        } else {
            SURFACE_0
        },
    );
}

fn draw_shop_overlay(
    b: &Battle,
    remaining: f32,
    weapons: &WeaponSprites,
    lang: Language,
    pointer: Vec2,
    time: f32,
) {
    let tr = |en, zh| lang.text(en, zh);
    let banner = if remaining > 0.0 {
        match lang {
            Language::English => format!("RESPAWN LOCKED ({remaining:.1}s)"),
            Language::SimplifiedChinese => format!("复活倒计时 ({remaining:.1} 秒)"),
        }
    } else {
        tr("READY TO RESPAWN", "复活已就绪 · 选装后点击确认复活").to_owned()
    };
    draw_flat_panel(
        Rect::new(120., 14., 240., 22.),
        SURFACE_1,
        if remaining > 0.0 { SEMANTIC_DANGER } else { ACCENT_GOLD },
    );
    center_label(
        &banner,
        19.,
        0.95,
        if remaining > 0.0 { ACCENT_GOLD } else { TEXT_PRIMARY },
    );

    let human_idx = b
        .fighters
        .iter()
        .position(|s| s.as_ref().is_some_and(|f| f.slot.role == crate::editor::combat::Role::Human));
    let gold = human_idx.map_or(0, |i| b.gold[i]);
    let owned_w = human_idx.map_or(WeaponKind::Pistol, |i| b.owned_weapon[i]);
    let ammo_packs = b.human_pending_ammo_packs();
    let current_armor = human_idx.map_or(0, |i| {
        let alive_tier = b.fighters[i]
            .as_ref()
            .filter(|f| f.hp > 0.)
            .map_or(0, |f| f.armor.level.tier());
        alive_tier.max(b.pending_armor[i].tier())
    });
    let has_throw = human_idx.is_some_and(|i| {
        let f_opt = b.fighters[i].as_ref();
        f_opt.is_some_and(|f| f.hp > 0. && f.loadout.slots[crate::grenade::SLOT_THROWABLE].is_some())
            || b.pending_throwable[i].is_some()
    });

    draw_flat_panel(Rect::new(22., 42., WIDTH - 44., 210.), SURFACE_1, BORDER_SUBTLE);
    let head = match lang {
        Language::English => format!("RESPAWN SHOP  ({gold}g)"),
        Language::SimplifiedChinese => format!("复活商城  (持有 {gold} 金币)"),
    };
    center_label(&head, 48., 1., GOLD);

    let names = crate::weapon_settings::WeaponProfiles::default();
    let list = crate::editor::combat::skirmish_weapons();
    for (i, &kind) in list.iter().take(12).enumerate() {
        let r = shop_weapon_rect(i);
        let item = ShopItem::Weapon(kind);
        let price = Battle::shop_price(item);
        let owned = owned_w == kind;
        let can_buy = !owned && gold >= price;
        let hover = can_buy && r.contains(pointer);
        draw_flat_panel(
            r,
            if owned || hover { SURFACE_HOVER } else { SURFACE_2 },
            if owned {
                ACCENT_GOLD
            } else if hover {
                BORDER_ACTIVE
            } else {
                BORDER_SUBTLE
            },
        );
        weapons.draw_display(kind, vec2(r.center().x, r.y + 8.), Vec2::X);
        let wname = names.name(kind, lang);
        let ws = ((r.w - 4.) / width(wname, 1.).max(1.)).min(0.75);
        label(
            wname,
            r.x + (r.w - width(wname, ws)) * 0.5,
            r.y + 15.,
            ws,
            if owned || can_buy { TEXT_PRIMARY } else { TEXT_MUTED },
        );
        let ptxt = if owned {
            tr("OWNED", "已装备").to_owned()
        } else {
            format!("{price}g")
        };
        let ps = ((r.w - 4.) / width(&ptxt, 1.).max(1.)).min(0.75);
        label(
            &ptxt,
            r.x + (r.w - width(&ptxt, ps)) * 0.5,
            r.y + 23.,
            ps,
            if owned {
                SEMANTIC_OK
            } else if can_buy {
                ACCENT_GOLD
            } else {
                SEMANTIC_DANGER
            },
        );
    }

    for (i, &lv) in ArmorLevel::ALL_VESTS.iter().enumerate() {
        let r = shop_gear_rect(i);
        let price = Battle::shop_price(ShopItem::Armor(lv));
        let owned = lv.tier() <= current_armor;
        let exact = lv.tier() == current_armor;
        let can_buy = !owned && gold >= price;
        let hover = can_buy && r.contains(pointer);
        draw_flat_panel(
            r,
            if exact || hover { SURFACE_HOVER } else { SURFACE_2 },
            if exact {
                ACCENT_GOLD
            } else if hover {
                BORDER_ACTIVE
            } else {
                BORDER_SUBTLE
            },
        );
        draw_armor_vest_icon(vec2(r.center().x, r.y + 9.), 7., ArmorState::from_level(lv));
        let aname = lv.name(lang);
        let as_ = ((r.w - 4.) / width(aname, 1.).max(1.)).min(0.72);
        label(
            aname,
            r.x + (r.w - width(aname, as_)) * 0.5,
            r.y + 18.,
            as_,
            if owned || can_buy { TEXT_PRIMARY } else { TEXT_MUTED },
        );
        let ptxt = if owned {
            tr("EQUIPPED", "已穿戴").to_owned()
        } else {
            format!("{price}g")
        };
        let ps = ((r.w - 4.) / width(&ptxt, 1.).max(1.)).min(0.72);
        label(
            &ptxt,
            r.x + (r.w - width(&ptxt, ps)) * 0.5,
            r.y + 27.,
            ps,
            if owned {
                SEMANTIC_OK
            } else if can_buy {
                ACCENT_GOLD
            } else {
                SEMANTIC_DANGER
            },
        );
    }

    for (i, &g) in GrenadeKind::ALL.iter().enumerate() {
        let r = shop_gear_rect(3 + i);
        let price = Battle::shop_price(ShopItem::Throwable(g));
        let can_buy = !has_throw && gold >= price;
        let hover = can_buy && r.contains(pointer);
        draw_flat_panel(
            r,
            if hover { SURFACE_HOVER } else { SURFACE_2 },
            if hover { BORDER_ACTIVE } else { BORDER_SUBTLE },
        );
        draw_grenade_icon(g, vec2(r.center().x, r.y + 9.), false, time);
        let gname = grenade_label(g, lang);
        let gs = ((r.w - 4.) / width(gname, 1.).max(1.)).min(0.72);
        label(
            gname,
            r.x + (r.w - width(gname, gs)) * 0.5,
            r.y + 18.,
            gs,
            if can_buy { IVORY } else { MUTED },
        );
        let ptxt = if has_throw {
            tr("FULL", "已持有").to_owned()
        } else {
            format!("{price}g")
        };
        let ps = ((r.w - 4.) / width(&ptxt, 1.).max(1.)).min(0.72);
        label(
            &ptxt,
            r.x + (r.w - width(&ptxt, ps)) * 0.5,
            r.y + 27.,
            ps,
            if has_throw {
                MUTED
            } else if can_buy {
                GOLD
            } else {
                CORAL
            },
        );
    }

    {
        let r = shop_gear_rect(6);
        let cal = crate::ammo::AmmoCaliber::for_weapon(owned_w);
        let price = Battle::shop_price(ShopItem::Ammo);
        let full = ammo_packs >= 4;
        let can_buy = cal.is_some() && !full && gold >= price;
        let hover = can_buy && r.contains(pointer);
        draw_flat_panel(
            r,
            if ammo_packs > 0 || hover { SURFACE_HOVER } else { SURFACE_2 },
            if hover {
                BORDER_ACTIVE
            } else if ammo_packs > 0 {
                ACCENT_GOLD
            } else {
                BORDER_SUBTLE
            },
        );
        rect(r.center().x - 5., r.y + 5., 10., 7., GOLD);
        rect(r.center().x - 4., r.y + 6., 8., 5., color_u8!(104, 72, 42, 255));
        let aname = if let Some(c) = cal {
            format!("+{}", c.pickup_box_count())
        } else {
            tr("AMMO", "弹药").to_owned()
        };
        let title_lbl = if ammo_packs > 0 {
            format!("{aname} x{ammo_packs}")
        } else {
            format!("{} {aname}", tr("AMMO", "弹药"))
        };
        let ts = ((r.w - 4.) / width(&title_lbl, 1.).max(1.)).min(0.72);
        label(
            &title_lbl,
            r.x + (r.w - width(&title_lbl, ts)) * 0.5,
            r.y + 18.,
            ts,
            if can_buy || ammo_packs > 0 { IVORY } else { MUTED },
        );
        let ptxt = if cal.is_none() {
            tr("MELEE", "近战").to_owned()
        } else if full {
            tr("MAX", "已满").to_owned()
        } else {
            format!("{price}g")
        };
        let ps = ((r.w - 4.) / width(&ptxt, 1.).max(1.)).min(0.72);
        label(
            &ptxt,
            r.x + (r.w - width(&ptxt, ps)) * 0.5,
            r.y + 27.,
            ps,
            if cal.is_none() || full {
                MUTED
            } else if can_buy {
                GOLD
            } else {
                CORAL
            },
        );
    }

    center_label(
        tr(
            "Shop only opens when respawning · Buy ammo & gear before deploying",
            "仅可在死亡复活时购买装备与弹药 · 锁定结束后点击下方确认复活",
        ),
        196.,
        0.72,
        MUTED,
    );
    draw_respawn_confirm_button(
        RESPAWN_CONFIRM_BTN,
        remaining,
        false,
        false,
        (0, 0),
        false,
        lang,
        pointer,
    );
}

fn draw_spectator_prep_overlay(
    game: &Game,
    b: &Battle,
    remaining: f32,
    lang: Language,
    time: f32,
    minimap_cache: &mut MinimapCache,
) {
    let tr = |en, zh| lang.text(en, zh);
    let (ready_cnt, total_cnt) = b.prep_ready_counts();
    let banner = match lang {
        Language::English => format!(
            "PRE-MATCH DEPLOYMENT · READY {ready_cnt}/{total_cnt} ({remaining:.1}s) · WAVE 1 STARTS WHEN ALL READY"
        ),
        Language::SimplifiedChinese => format!(
            "全员战前选点准备 · 已就绪 {ready_cnt}/{total_cnt} ({remaining:.1}s) · 全部准备后开启第一波"
        ),
    };
    draw_flat_panel(
        Rect::new(10., 4., WIDTH - 20., 20.),
        SURFACE_1,
        BORDER_SUBTLE,
    );
    rect(10., 4., WIDTH - 20., 2., ACCENT_GOLD);
    center_label(&banner, 9., 0.80, ACCENT_GOLD);

    // Left panel: Fighter readiness roster
    draw_flat_panel(Rect::new(10., 27., 244., 237.), SURFACE_1, BORDER_SUBTLE);
    label(
        tr("PLAYER DEPLOY STATUS", "参战单位选点与准备状态"),
        16.,
        32.,
        0.78,
        IVORY,
    );
    let active_ids: Vec<usize> = b
        .fighters
        .iter()
        .enumerate()
        .filter_map(|(i, s)| s.as_ref().map(|_| i))
        .collect();
    let two_cols = active_ids.len() > 12;
    let rows_per_col = if two_cols { 16 } else { active_ids.len().max(1) };
    let col_w = if two_cols { 114.0 } else { 232.0 };
    let row_h = if two_cols { 12.8 } else { 16.5 };
    for (pos_idx, &slot) in active_ids.iter().enumerate() {
        let col = if two_cols { pos_idx / rows_per_col } else { 0 };
        let row = if two_cols { pos_idx % rows_per_col } else { pos_idx };
        if col >= 2 {
            break;
        }
        let rx = 16.0 + col as f32 * (col_w + 4.0);
        let ry = 46.0 + row as f32 * row_h;
        let ready = b.prep_ready[slot];
        let accent = fighter_accent(b, slot);
        rect(
            rx,
            ry,
            col_w,
            row_h - 2.0,
            if ready { color_u8!(18, 32, 38, 255) } else { INK },
        );
        rect(rx, ry, 2.5, row_h - 2.0, accent);
        let who = fighter_display_name(b, slot, lang);
        let status_txt = if ready {
            match b.selected_spawn[slot] {
                Some(SpawnChoice::Point(pt)) => match lang {
                    Language::English => format!("#{} RDY", pt + 1),
                    Language::SimplifiedChinese => format!("#{} 就绪", pt + 1),
                },
                _ => tr("RDY", "就绪").to_owned(),
            }
        } else {
            tr("PICKING", "选点中").to_owned()
        };
        let st_scale = if two_cols { 0.48 } else { 0.60 };
        let st_w = width(&status_txt, st_scale);
        let name_max_w = (col_w - st_w - 10.0).max(20.0);
        let name_scale = (name_max_w / width(&who, 1.).max(1.)).min(if two_cols { 0.52 } else { 0.66 });
        let text_y = ry + (row_h - 2.0 - crate::pixel_text::height(&who, name_scale)) * 0.5;
        label(&who, rx + 5.0, text_y, name_scale, accent);
        label(
            &status_txt,
            rx + col_w - st_w - 3.0,
            ry + (row_h - 2.0 - crate::pixel_text::height(&status_txt, st_scale)) * 0.5,
            st_scale,
            if ready { SEMANTIC_OK } else { TEXT_MUTED },
        );
    }

    // Right panel: Tactical Deploy Map (Spectator sees all bots' opening picks)
    draw_flat_panel(Rect::new(258., 27., 212., 237.), SURFACE_1, BORDER_SUBTLE);
    label(
        tr("TACTICAL DEPLOY MAP", "战术部署地图（实时选点）"),
        266.,
        31.,
        0.76,
        IVORY,
    );
    rect(
        SPAWN_MAP_ORIGIN.x - 1.,
        SPAWN_MAP_ORIGIN.y - 1.,
        SPAWN_MAP_EXTENT + 2.,
        SPAWN_MAP_EXTENT + 2.,
        EDGE,
    );
    minimap_cache.draw_terrain(game, b, SPAWN_MAP_ORIGIN, SPAWN_MAP_EXTENT, true, true, lang);
    let world_size = b.board.size();
    let to_map = |world: Vec2| SPAWN_MAP_ORIGIN + world * SPAWN_MAP_EXTENT / world_size;
    for (idx, &tile) in b.spawn_points.iter().enumerate() {
        let p = to_map(crate::editor::board::center(tile)).round();
        let any_picked = b
            .fighters
            .iter()
            .enumerate()
            .any(|(j, s)| s.is_some() && b.selected_spawn[j] == Some(SpawnChoice::Point(idx)));
        if any_picked {
            draw_circle_lines(p.x, p.y, 7.2 + (time * 4.5).sin() * 1.1, 1.1, AQUA);
        }
        draw_circle(p.x, p.y, 5.5, color_u8!(12, 18, 28, 235));
        draw_circle_lines(
            p.x,
            p.y,
            5.5,
            1.2,
            if any_picked { AQUA } else { IVORY },
        );
        let nstr = format!("{}", idx + 1);
        let ns = 0.60;
        let nw = width(&nstr, ns);
        let nh = crate::pixel_text::height(&nstr, ns);
        label(
            &nstr,
            (p.x - nw * 0.5).round(),
            (p.y - nh * 0.5).round(),
            ns,
            if any_picked { GOLD } else { IVORY },
        );
        let mut pips = 0usize;
        for (j, slot) in b.fighters.iter().enumerate() {
            if slot.is_some() && b.selected_spawn[j] == Some(SpawnChoice::Point(idx)) {
                let px = p.x - 5.0 + (pips as f32) * 3.5;
                let py = p.y + 7.5;
                rect(px - 1., py - 1., 3., 3., INK);
                rect(px, py, 2., 2., fighter_accent(b, j));
                pips += 1;
            }
        }
    }
    let legend = tr(
        "● Spawn Point   ■ Ready Bot",
        "●出生点   ■已选点准备的人机",
    );
    let lscale = (196. / width(legend, 1.).max(1.)).min(0.54);
    label(legend, 268., 242., lscale, MUTED);
}

fn draw_respawn_overlay(
    game: &Game,
    b: &Battle,
    remaining: f32,
    weapons: &WeaponSprites,
    lang: Language,
    pointer: Vec2,
    time: f32,
    minimap_cache: &mut MinimapCache,
) {
    if b.rules.battle().elimination {
        return survival::deploy(game, b, pointer, minimap_cache,lang);
    }
    if b.rules.play_mode == PlayMode::ControlPoint {
        draw_shop_overlay(b, remaining, weapons, lang, pointer, time);
        return;
    }
    let tr = |en, zh| lang.text(en, zh);
    let prep = b.is_prep_phase();
    let human_slot = b
        .fighters
        .iter()
        .position(|s| s.as_ref().is_some_and(|f| f.slot.role == crate::editor::combat::Role::Human));
    if prep && human_slot.is_none() {
        draw_spectator_prep_overlay(game, b, remaining, lang, time, minimap_cache);
        return;
    }
    let selected_spawn = b.human_selected_spawn();
    let ally_blocked = !prep
        && matches!(selected_spawn, Some(SpawnChoice::Ally(a)) if b.is_ally_in_combat(a));
    let (ready_cnt, total_cnt) = b.prep_ready_counts();

    // Top status banner
    let banner = if prep {
        match lang {
            Language::English => {
                format!("PRE-MATCH PREP · READY {ready_cnt}/{total_cnt} ({remaining:.1}s)")
            }
            Language::SimplifiedChinese => {
                format!("战前准备 · 已就绪 {ready_cnt}/{total_cnt} ({remaining:.1}s · 全员准备后开启第一波)")
            }
        }
    } else if remaining > 0.0 {
        match lang {
            Language::English => format!("RESPAWN LOCKED ({remaining:.1}s) · PICK LOADOUT & SPAWN"),
            Language::SimplifiedChinese => format!("阵亡整备 ({remaining:.1}s) · 可选装与选择出生点"),
        }
    } else {
        tr(
            "READY TO DEPLOY · CLICK SPAWN OR SAFE ALLY",
            "复活已就绪 · 选择出生点或安全队友旁部署",
        )
        .to_owned()
    };
    let top_ban = Rect::new(10., 4., WIDTH - 20., 20.);
    let accent_ban = if prep {
        ACCENT_GOLD
    } else if remaining > 0.0 {
        SEMANTIC_DANGER
    } else {
        SEMANTIC_OK
    };
    draw_flat_panel(top_ban, SURFACE_1, BORDER_SUBTLE);
    rect(top_ban.x, top_ban.y, top_ban.w, 2., accent_ban);
    label(
        &banner,
        ((WIDTH - width(&banner, 0.84)) * 0.5).round(),
        9.,
        0.84,
        if prep || remaining > 0.0 {
            ACCENT_GOLD
        } else {
            TEXT_PRIMARY
        },
    );

    // Left panel: Loadout + Deploy summary + Confirm button
    let left_p = Rect::new(10., 27., 244., 237.);
    draw_flat_panel(left_p, SURFACE_1, BORDER_SUBTLE);
    label(
        tr("WEAPONS (1-9/0)", "选择主战武器 (1-9/0)"),
        14.,
        31.,
        0.78,
        TEXT_PRIMARY,
    );

    let selected = b.human().map_or(WeaponKind::Carbine, |f| f.pending_weapon);
    let selected_throw = human_slot
        .and_then(|i| b.pending_throwable[i])
        .unwrap_or(b.rules.human_throwable);
    let list = crate::editor::combat::skirmish_weapons();
    let count = list.len().min(12);
    let names = crate::weapon_settings::WeaponProfiles::default();

    for (i, &kind) in list.iter().take(12).enumerate() {
        let r = respawn_card_rect(i, count);
        let lock_lives = b.human_weapon_lock_remaining(kind);
        let locked = lock_lives > 0;
        let picked = !locked && kind == selected;
        let hover = !locked && r.contains(pointer);
        if locked {
            draw_rectangle(r.x, r.y, r.w, r.h, color_u8!(15, 19, 27, 225));
            draw_hairline_rect(r, color_u8!(140, 72, 78, 52));
        } else {
            let fill = if picked {
                SURFACE_HOVER
            } else if hover {
                SURFACE_HOVER
            } else {
                SURFACE_2
            };
            let border = if picked {
                ACCENT_GOLD
            } else if hover {
                BORDER_ACTIVE
            } else {
                BORDER_SUBTLE
            };
            draw_flat_panel(r, fill, border);
            if picked {
                draw_rectangle(r.x + 1., r.y + 2., 2., r.h - 4., ACCENT_GOLD);
            }
        }
        weapons.draw_display(kind, vec2(r.center().x, r.y + 8.5), Vec2::X);
        if i < 10 {
            let key_lbl = if i == 9 {
                "0".to_owned()
            } else {
                (i + 1).to_string()
            };
            label(&key_lbl, r.x + 2., r.y + 2., 0.7, MUTED);
        }
        if locked {
            let ltxt = match lang {
                Language::English => format!("L{lock_lives}"),
                Language::SimplifiedChinese => format!("锁{lock_lives}"),
            };
            let lw = width(&ltxt, 0.68);
            label(&ltxt, r.right() - lw - 2., r.y + 2., 0.68, CORAL);
        }
        let wname = names.name(kind, lang);
        let max_w = r.w - 4.;
        let s = (max_w / width(wname, 1.).max(1.)).min(0.76);
        label(
            wname,
            r.x + (r.w - width(wname, s)) * 0.5,
            r.y + 15.5,
            s,
            if locked {
                color_u8!(110, 118, 128, 255)
            } else if picked {
                GOLD
            } else {
                IVORY
            },
        );
    }

    label(tr("THROWABLE", "携带投掷物"), 14., 150., 0.74, MUTED);
    for (i, &gkind) in GrenadeKind::ALL.iter().enumerate() {
        let r = respawn_throw_rect(i);
        let picked = gkind == selected_throw;
        let hover = r.contains(pointer);
        let fill = if picked || hover { SURFACE_HOVER } else { SURFACE_2 };
        let border = if picked {
            ACCENT_GOLD
        } else if hover {
            BORDER_ACTIVE
        } else {
            BORDER_SUBTLE
        };
        draw_flat_panel(r, fill, border);
        draw_grenade_icon(gkind, vec2(r.x + 10., r.center().y), false, time);
        let gname = grenade_label(gkind, lang);
        let gs = ((r.w - 19.) / width(gname, 1.).max(1.)).min(0.74);
        label_shadow(
            gname,
            r.x + 18.,
            r.center().y - crate::pixel_text::height(gname, gs) * 0.5,
            gs,
            if picked { GOLD } else { IVORY },
        );
    }

    // Spawn selection status card
    let status_r = Rect::new(14., 184., 236., 42.);
    draw_flat_panel(
        status_r,
        SURFACE_0,
        if ally_blocked { SEMANTIC_DANGER } else { BORDER_SUBTLE },
    );
    let spawn_line = match selected_spawn {
        Some(SpawnChoice::Point(idx)) => match lang {
            Language::English => format!("DEPLOY: SPAWN POINT #{}", idx + 1),
            Language::SimplifiedChinese => format!("当前选择部署点：出生点 #{}", idx + 1),
        },
        Some(SpawnChoice::Ally(ally)) => {
            let who = fighter_display_name(b, ally, lang);
            if b.is_ally_in_combat(ally) {
                match lang {
                    Language::English => format!("ALLY {who}: IN COMBAT (UNSAFE)"),
                    Language::SimplifiedChinese => format!("队友 {who} 正在交战 · 无法部署!"),
                }
            } else {
                match lang {
                    Language::English => format!("DEPLOY: ON ALLY {who} (SAFE)"),
                    Language::SimplifiedChinese => format!("部署位置：队友 {who} 旁（安全）"),
                }
            }
        }
        None => tr("DEPLOY: AUTO SAFE SPAWN", "当前部署：自动安全出生点").to_owned(),
    };
    let sl_scale = (224. / width(&spawn_line, 1.).max(1.)).min(0.76);
    label(
        &spawn_line,
        20.,
        191.,
        sl_scale,
        if ally_blocked { CORAL } else { GOLD },
    );
    let sub_line = if prep {
        tr(
            "Click spawn points (1..N) on map · Allies share team view only",
            "点击右侧数字出生点部署 · 仅可见己方队友选择，敌方出生点隐藏",
        )
    } else {
        tr(
            "Click spawn points or safe teammates · Red ▲ = ally-spotted enemies",
            "可点右侧出生点或未交战队友复活 · 红▲为队友视野内敌人",
        )
    };
    let sub_scale = (224. / width(sub_line, 1.).max(1.)).min(0.56);
    label(sub_line, 20., 207., sub_scale, MUTED);

    draw_respawn_confirm_button(
        DEPLOY_CONFIRM_BTN,
        remaining,
        prep,
        b.is_human_prep_ready(),
        (ready_cnt, total_cnt),
        ally_blocked,
        lang,
        pointer,
    );

    // Right panel: Battlefield Tactical Spawn Map
    let right_p = Rect::new(258., 27., 212., 237.);
    draw_flat_panel(right_p, SURFACE_1, BORDER_SUBTLE);
    label(
        tr("TACTICAL DEPLOY MAP", "战术部署地图（左键选点）"),
        266.,
        31.,
        0.76,
        TEXT_PRIMARY,
    );
    draw_flat_panel(
        Rect::new(
            SPAWN_MAP_ORIGIN.x - 1.,
            SPAWN_MAP_ORIGIN.y - 1.,
            SPAWN_MAP_EXTENT + 2.,
            SPAWN_MAP_EXTENT + 2.,
        ),
        SURFACE_0,
        BORDER_SUBTLE,
    );
    minimap_cache.draw_terrain(game, b, SPAWN_MAP_ORIGIN, SPAWN_MAP_EXTENT, true, true, lang);

    let world_size = b.board.size();
    let to_map = |world: Vec2| SPAWN_MAP_ORIGIN + world * SPAWN_MAP_EXTENT / world_size;
    let viewer_team = human_slot.map(|i| b.team_of(i));

    // Control zones (if any) & smoke/fire hazards
    for z in &b.zones {
        let zp = to_map(z.pos).round();
        let zr = (z.radius * SPAWN_MAP_EXTENT / world_size).max(4.0);
        let zc = match z.owner {
            Some(t) if !z.contested => crate::editor::team_color(t),
            _ if z.contested => GOLD,
            _ => MUTED,
        };
        draw_circle(zp.x, zp.y, zr, Color { a: 0.22, ..zc });
        draw_circle_lines(zp.x, zp.y, zr, 1.0, zc);
    }
    for fz in &b.grenades.fires {
        let p = to_map(fz.origin).round();
        diamond(p.x, p.y, 2, color_u8!(255, 128, 42, 235));
    }

    // Random tactical spawn points (teammates' selected points visible; enemies' hidden)
    for (idx, &tile) in b.spawn_points.iter().enumerate() {
        let p = to_map(crate::editor::board::center(tile)).round();
        let is_sel = selected_spawn == Some(SpawnChoice::Point(idx));
        let hover = p.distance(pointer) <= 9.0;
        let pulse = 7.5 + (time * 5.0).sin() * 1.4;
        if is_sel {
            draw_circle_lines(p.x, p.y, pulse, 1.4, GOLD);
        } else if hover {
            draw_circle_lines(p.x, p.y, 8.0, 1.1, AQUA);
        }
        draw_circle(p.x, p.y, 5.5, color_u8!(12, 18, 28, 235));
        draw_circle_lines(
            p.x,
            p.y,
            5.5,
            1.2,
            if is_sel {
                GOLD
            } else if hover {
                AQUA
            } else {
                IVORY
            },
        );
        let nstr = format!("{}", idx + 1);
        let ns = 0.60;
        let nw = width(&nstr, ns);
        let nh = crate::pixel_text::height(&nstr, ns);
        label(
            &nstr,
            (p.x - nw * 0.5).round(),
            (p.y - nh * 0.5).round(),
            ns,
            if is_sel { GOLD } else { IVORY },
        );

        // Team-only spawn pips (strictly filtered to viewer_team)
        if let Some(vt) = viewer_team {
            let mut ally_pips = 0usize;
            for (j, slot) in b.fighters.iter().enumerate() {
                if Some(j) == human_slot || b.team_of(j) != vt || slot.is_none() {
                    continue;
                }
                if b.selected_spawn[j] == Some(SpawnChoice::Point(idx)) {
                    let px = p.x - 4.0 + (ally_pips as f32) * 3.5;
                    let py = p.y + 7.5;
                    rect(px - 1., py - 1., 3., 3., INK);
                    rect(px, py, 2., 2., crate::editor::team_color(vt));
                    ally_pips += 1;
                }
            }
        }
    }

    // Live teammates & teammate-spotted enemies during battle
    if !prep && let Some(vt) = viewer_team {
        // Enemies visible in ANY alive teammate's vision
        for ej in b.teammate_spotted_enemies(vt) {
            if let Some(ef) = b.fighters[ej].as_ref().filter(|f| f.hp > 0.0) {
                let ep = to_map(ef.pos).round();
                let ecol = color_u8!(255, 58, 58, 245);
                draw_triangle(
                    ep + vec2(0.0, -4.5),
                    ep + vec2(-3.8, 3.2),
                    ep + vec2(3.8, 3.2),
                    INK,
                );
                draw_triangle(
                    ep + vec2(0.0, -3.5),
                    ep + vec2(-2.8, 2.5),
                    ep + vec2(2.8, 2.5),
                    ecol,
                );
            }
        }
        // Alive teammates (out-of-combat = selectable AQUA; in-combat = CORAL warning)
        for (j, slot) in b.fighters.iter().enumerate() {
            if Some(j) == human_slot || b.team_of(j) != vt {
                continue;
            }
            let Some(af) = slot.as_ref().filter(|f| f.hp > 0.0) else {
                continue;
            };
            let ap = to_map(af.pos).round();
            let combat = b.is_ally_in_combat(j);
            let is_sel = selected_spawn == Some(SpawnChoice::Ally(j));
            let hover = !combat && ap.distance(pointer) <= 9.0;
            if is_sel {
                draw_circle_lines(ap.x, ap.y, 7.5 + (time * 5.0).sin() * 1.3, 1.4, GOLD);
            } else if hover {
                draw_circle_lines(ap.x, ap.y, 7.5, 1.1, AQUA);
            } else if !combat {
                draw_circle_lines(ap.x, ap.y, 6.2, 0.9, color_u8!(117, 224, 205, 160));
            }
            let dcol = if is_sel {
                GOLD
            } else if combat {
                CORAL
            } else {
                AQUA
            };
            diamond(ap.x, ap.y, 4, INK);
            diamond(ap.x, ap.y, 2, dcol);
            let tag = if combat {
                tr("COMBAT", "交战")
            } else {
                tr("SAFE", "安全")
            };
            let tw = width(tag, 0.45);
            outlined_label(tag, (ap.x - tw * 0.5).round(), ap.y - 10., 0.45, dcol);
        }
    }

    let legend = tr(
        "● Spawn   ◆ Safe Ally   ▲ Ally-Spotted Enemy",
        "●出生点   ◆安全队友   ▲队友视野内敌人",
    );
    let lscale = (196. / width(legend, 1.).max(1.)).min(0.54);
    label(legend, 268., 242., lscale, MUTED);
}

fn perimeter_len() -> f32 {
    2.0 * (WIDTH + HEIGHT)
}

fn perimeter_edge_at(s: f32) -> (Vec2, Vec2) {
    let perim = perimeter_len();
    let s = s.rem_euclid(perim);
    if s < WIDTH {
        (vec2(s, 0.0), vec2(0.0, 1.0))
    } else if s < WIDTH + HEIGHT {
        (vec2(WIDTH, s - WIDTH), vec2(-1.0, 0.0))
    } else if s < 2.0 * WIDTH + HEIGHT {
        (vec2(WIDTH - (s - WIDTH - HEIGHT), HEIGHT), vec2(0.0, -1.0))
    } else {
        (vec2(0.0, HEIGHT - (s - 2.0 * WIDTH - HEIGHT)), vec2(1.0, 0.0))
    }
}

fn hit_to_perimeter(dir: Vec2) -> f32 {
    let hx = WIDTH * 0.5;
    let hy = HEIGHT * 0.5;
    let tx = if dir.x.abs() > 1e-4 {
        hx / dir.x.abs()
    } else {
        f32::INFINITY
    };
    let ty = if dir.y.abs() > 1e-4 {
        hy / dir.y.abs()
    } else {
        f32::INFINITY
    };
    let hit = vec2(hx, hy) + dir * tx.min(ty);
    if tx < ty {
        if dir.x >= 0.0 {
            WIDTH + hit.y.clamp(0.0, HEIGHT)
        } else {
            2.0 * WIDTH + HEIGHT + (HEIGHT - hit.y.clamp(0.0, HEIGHT))
        }
    } else if dir.y <= 0.0 {
        hit.x.clamp(0.0, WIDTH)
    } else {
        WIDTH + HEIGHT + (WIDTH - hit.x.clamp(0.0, WIDTH))
    }
}

fn lerp_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> Color {
    Color::new(
        (a.0 as f32 + (b.0 as f32 - a.0 as f32) * t) / 255.0,
        (a.1 as f32 + (b.1 as f32 - a.1 as f32) * t) / 255.0,
        (a.2 as f32 + (b.2 as f32 - a.2 as f32) * t) / 255.0,
        1.0,
    )
}

fn apple_glow_color(t: f32, urgency: u8) -> Color {
    let stops: [(u8, u8, u8); 4] = match urgency {
        2 => [
            (255, 84, 178),
            (255, 136, 68),
            (255, 214, 108),
            (186, 108, 255),
        ],
        1 => [
            (68, 224, 255),
            (168, 114, 255),
            (255, 92, 190),
            (255, 196, 106),
        ],
        _ => [
            (64, 226, 255),
            (92, 164, 255),
            (174, 122, 255),
            (244, 118, 210),
        ],
    };
    let scaled = t.rem_euclid(1.0) * stops.len() as f32;
    let idx = (scaled.floor() as usize) % stops.len();
    let next = (idx + 1) % stops.len();
    lerp_rgb(stops[idx], stops[next], scaled - scaled.floor())
}

fn draw_sound_prints(game: &Game, world_view: MapView) {
    if game.sound_prints.is_empty() {
        return;
    }
    let has_observer = game.has_live_player()
        || game.battle.as_ref().and_then(|b| b.observed()).is_some();
    if !has_observer {
        return;
    }
    let screen_center = vec2(WIDTH * 0.5, HEIGHT * 0.5);

    let perim = perimeter_len();
    let corners = [0.0, WIDTH, WIDTH + HEIGHT, 2.0 * WIDTH + HEIGHT];
    let layers: [(f32, f32, f32); 5] = [
        (1.00, 0.18, 0.00),
        (0.70, 0.30, 0.00),
        (0.44, 0.50, 0.06),
        (0.22, 0.76, 0.18),
        (0.10, 0.96, 0.45),
    ];

    for print in &game.sound_prints {
        let dir = (world_view.screen_at(print.pos) - screen_center).normalize_or_zero();
        if dir == Vec2::ZERO {
            continue;
        }
        let intensity = print.intensity.clamp(0.0, 1.0);
        if intensity <= 0.0 {
            continue;
        }
        let fade = (1.0 - print.age / print.ttl).clamp(0.0, 1.0);
        if fade <= 0.01 {
            continue;
        }
        let urgency = match print.kind {
            crate::sound_print::SoundKind::Explosion
            | crate::sound_print::SoundKind::Gunshot
            | crate::sound_print::SoundKind::HeavyShot => 2,
            crate::sound_print::SoundKind::Reload
            | crate::sound_print::SoundKind::Grenade
            | crate::sound_print::SoundKind::Bolt => 1,
            _ => 0,
        };
        let (half_span, max_depth) = match urgency {
            2 => (
                72.0 + intensity * 145.0,
                (18.0 + intensity * 28.0) * (0.55 + 0.45 * fade),
            ),
            1 => (
                54.0 + intensity * 105.0,
                (14.0 + intensity * 22.0) * (0.55 + 0.45 * fade),
            ),
            _ => (
                42.0 + intensity * 82.0,
                (11.0 + intensity * 17.0) * (0.55 + 0.45 * fade),
            ),
        };
        let base_alpha = (0.58 + 0.42 * intensity) * fade.powf(0.75);
        let phase = print.pos.x * 0.013 + print.pos.y * 0.017;
        let s_center = hit_to_perimeter(dir);
        let s_start = s_center - half_span;
        let span = half_span * 2.0;

        // Subdivide along uniform steps plus exact corner crossings so every strip quad sits on one flat border.
        let mut stops: Vec<f32> = (0..=28).map(|i| i as f32 / 28.0).collect();
        for c in corners {
            let k = ((s_start - c) / perim).floor() as i32;
            for offset in k..=k + 2 {
                let tc = (c + offset as f32 * perim - s_start) / span;
                if tc > 0.002 && tc < 0.998 {
                    stops.push(tc);
                }
            }
        }
        stops.sort_by(|a, b| a.total_cmp(b));
        stops.dedup_by(|a, b| (*a - *b).abs() < 0.002);

        let pulse = 0.94 + 0.06 * (game.time * 7.5 + phase * std::f32::consts::TAU).sin();
        let bounds = vec2(WIDTH, HEIGHT);

        for seg in 0..stops.len().saturating_sub(1) {
            let t0 = stops[seg];
            let t1 = stops[seg + 1];
            let tm = 0.5 * (t0 + t1);
            let s0 = s_start + t0 * span;
            let s1 = s_start + t1 * span;
            let sm = s_start + tm * span;
            let (_, n_edge) = perimeter_edge_at(sm);
            let (p0, _) = perimeter_edge_at(s0);
            let (p1, _) = perimeter_edge_at(s1);

            let u0 = t0 * 2.0 - 1.0;
            let u1 = t1 * 2.0 - 1.0;
            let um = tm * 2.0 - 1.0;
            let bell0 = (1.0 - u0 * u0).max(0.0);
            let bell1 = (1.0 - u1 * u1).max(0.0);
            let bellm = (1.0 - um * um).max(0.0);
            if bellm <= 0.002 {
                continue;
            }
            let hue_t = (um * 0.55 + game.time * 0.7 + phase).rem_euclid(1.0);
            let glow = apple_glow_color(hue_t, urgency);

            for &(depth_frac, alpha_mult, white_mix) in &layers {
                let d0 = (max_depth * pulse * depth_frac * (0.25 + 0.75 * bell0)).max(0.5);
                let d1 = (max_depth * pulse * depth_frac * (0.25 + 0.75 * bell1)).max(0.5);
                let p0_in = (p0 + n_edge * d0).clamp(Vec2::ZERO, bounds);
                let p1_in = (p1 + n_edge * d1).clamp(Vec2::ZERO, bounds);
                let col = Color::new(
                    glow.r + (1.0 - glow.r) * white_mix,
                    glow.g + (1.0 - glow.g) * white_mix,
                    glow.b + (1.0 - glow.b) * white_mix,
                    (base_alpha * alpha_mult * (0.35 + 0.65 * bellm)).clamp(0.0, 1.0),
                );
                draw_triangle(p0, p1, p1_in, col);
                draw_triangle(p0, p1_in, p0_in, col);
            }
        }

        // Smooth bevel across any window corners crossed by this glow arc.
        for c in corners {
            let k = ((s_start - c) / perim).floor() as i32;
            for offset in k..=k + 2 {
                let sc = c + offset as f32 * perim;
                let tc = (sc - s_start) / span;
                if tc <= 0.002 || tc >= 0.998 {
                    continue;
                }
                let u = tc * 2.0 - 1.0;
                let bell = (1.0 - u * u).max(0.0);
                if bell <= 0.01 {
                    continue;
                }
                let (pc, n_after) = perimeter_edge_at(sc + 0.05);
                let (_, n_before) = perimeter_edge_at(sc - 0.05);
                let diag = (n_before + n_after).normalize_or_zero();
                let hue_t = (u * 0.55 + game.time * 0.7 + phase).rem_euclid(1.0);
                let glow = apple_glow_color(hue_t, urgency);
                for &(depth_frac, alpha_mult, white_mix) in &layers {
                    let dc = (max_depth * pulse * depth_frac * (0.25 + 0.75 * bell)).max(0.5);
                    let pa = (pc + n_before * dc).clamp(Vec2::ZERO, bounds);
                    let pb = (pc + n_after * dc).clamp(Vec2::ZERO, bounds);
                    let pm = (pc + diag * (dc * 0.78)).clamp(Vec2::ZERO, bounds);
                    let col = Color::new(
                        glow.r + (1.0 - glow.r) * white_mix,
                        glow.g + (1.0 - glow.g) * white_mix,
                        glow.b + (1.0 - glow.b) * white_mix,
                        (base_alpha * alpha_mult * (0.35 + 0.65 * bell)).clamp(0.0, 1.0),
                    );
                    draw_triangle(pc, pa, pm, col);
                    draw_triangle(pc, pm, pb, col);
                }
            }
        }

        // Semantic center icon on each directional sound edge glow for instant multi-way readability.
        let (pc, n_in) = perimeter_edge_at(s_center);
        let ic = (pc + n_in * 7.5).clamp(vec2(5.0, 5.0), bounds - vec2(5.0, 5.0)).round();
        let ia = base_alpha.clamp(0.25, 1.0);
        match print.kind {
            crate::sound_print::SoundKind::WalkStep
            | crate::sound_print::SoundKind::RunStep
            | crate::sound_print::SoundKind::JumpLand => {
                let c = with_alpha(TEXT_SECONDARY, ia);
                let tang = vec2(-n_in.y, n_in.x);
                let a = (ic - tang * 1.6).round();
                let b = (ic + tang * 1.6).round();
                draw_rectangle(a.x - 1.0, a.y - 1.0, 2.0, 2.0, c);
                draw_rectangle(b.x - 1.0, b.y - 1.0, 2.0, 2.0, c);
            }
            crate::sound_print::SoundKind::Gunshot
            | crate::sound_print::SoundKind::HeavyShot
            | crate::sound_print::SoundKind::Bolt => {
                let c = with_alpha(color_u8!(245, 78, 78, 255), ia);
                let tip = ic + n_in * 3.0;
                let base = ic - n_in * 2.0;
                let perp = vec2(-n_in.y, n_in.x) * 2.0;
                draw_triangle(tip, base + perp, base - perp, c);
            }
            crate::sound_print::SoundKind::Explosion
            | crate::sound_print::SoundKind::Grenade => {
                let c = with_alpha(color_u8!(255, 148, 48, 255), ia);
                let tang = vec2(-n_in.y, n_in.x);
                for off in [-2.0f32, 2.0] {
                    let b = ic + tang * off - n_in * 1.5;
                    draw_triangle(b + n_in * 4.5, b - tang * 1.6, b + tang * 1.6, c);
                }
            }
            _ => {
                let c = with_alpha(ACCENT_GOLD, ia);
                draw_line(ic.x - 2.0, ic.y, ic.x + 2.0, ic.y, 1.0, c);
                draw_line(ic.x, ic.y - 2.0, ic.x, ic.y + 2.0, 1.0, c);
            }
        }
    }
}

fn draw_sound_waves(game: &Game) {
    for wave in &game.sound_waves {
        if wave.loudness <= 1.0 || wave.max_age <= 0.0 {
            continue;
        }
        let speed = wave.speed.max(60.0);
        let front = (wave.age * speed).min(wave.loudness);
        let hold = (wave.loudness / speed).min(wave.max_age * 0.85);
        let life_fade = if wave.age < hold {
            1.0
        } else {
            let tail = (wave.max_age - hold).max(0.15);
            (1.0 - (wave.age - hold) / tail).clamp(0.0, 1.0)
        };
        if life_fade <= 0.01 {
            continue;
        }
        for ray in &wave.rays {
            for pair in ray.points.windows(2) {
                let (p0, d0) = pair[0];
                let (p1, d1) = pair[1];
                if d0 >= front || d0 >= wave.loudness {
                    break;
                }
                let (end_p, end_d) = if d1 > front {
                    let t = ((front - d0) / (d1 - d0).max(1e-4)).clamp(0.0, 1.0);
                    (p0.lerp(p1, t), front)
                } else {
                    (p1, d1)
                };
                let mid_d = (d0 + end_d) * 0.5;
                let dist_fade = (1.0 - mid_d / wave.loudness).clamp(0.0, 1.0);
                let alpha = dist_fade.powf(1.25) * life_fade * 0.95;
                if alpha > 0.015 {
                    draw_line(
                        p0.x,
                        p0.y,
                        end_p.x,
                        end_p.y,
                        1.0,
                        Color::new(1.0, 1.0, 1.0, alpha),
                    );
                }
            }
        }
    }
}

struct TeamSummary {
    team: u8,
    members: Vec<usize>,
    kills: u32,
    deaths: u32,
    damage: u64,
    alive: usize,
    cp_score: f32,
}

fn ranked_teams(b: &crate::editor::combat::Battle) -> Vec<TeamSummary> {
    let mut teams: Vec<TeamSummary> = Vec::new();
    for (i, slot) in b.fighters.iter().enumerate() {
        let Some(f) = slot.as_ref() else {
            continue;
        };
        if b.rules.battle().guards && i >= crate::editor::combat::guards::FIRST {
            continue;
        }
        let t = b.team_of(i);
        let st = b.stats[i];
        let entry = if let Some(existing) = teams.iter_mut().find(|g| g.team == t) {
            existing
        } else {
            teams.push(TeamSummary {
                team: t,
                members: Vec::new(),
                kills: 0,
                deaths: 0,
                damage: 0,
                alive: 0,
                cp_score: b.team_scores.get(usize::from(t)).copied().unwrap_or(0.0),
            });
            teams.last_mut().unwrap()
        };
        entry.members.push(i);
        entry.kills += u32::from(st.eliminations);
        entry.deaths += u32::from(st.deaths);
        entry.damage += u64::from(st.damage);
        if f.hp > 0.0 {
            entry.alive += 1;
        }
    }
    let dm = b.is_deathmatch();
    let is_cp = b.rules.play_mode == PlayMode::ControlPoint;
    for t in &mut teams {
        t.members.sort_by(|&a, &b_idx| {
            let sa = b.stats[a];
            let sb = b.stats[b_idx];
            if dm {
                sb.eliminations
                    .cmp(&sa.eliminations)
                    .then_with(|| sb.damage.cmp(&sa.damage))
                    .then_with(|| sa.deaths.cmp(&sb.deaths))
                    .then_with(|| a.cmp(&b_idx))
            } else {
                let alive_a = b.fighters[a].as_ref().is_some_and(|f| f.hp > 0.);
                let alive_b = b.fighters[b_idx].as_ref().is_some_and(|f| f.hp > 0.);
                alive_b
                    .cmp(&alive_a)
                    .then_with(|| sb.eliminations.cmp(&sa.eliminations))
                    .then_with(|| sb.damage.cmp(&sa.damage))
                    .then_with(|| a.cmp(&b_idx))
            }
        });
    }
    teams.sort_by(|a, b_team| {
        if is_cp {
            b_team
                .cp_score
                .total_cmp(&a.cp_score)
                .then_with(|| b_team.kills.cmp(&a.kills))
                .then_with(|| b_team.damage.cmp(&a.damage))
                .then_with(|| a.team.cmp(&b_team.team))
        } else if dm {
            b_team
                .kills
                .cmp(&a.kills)
                .then_with(|| b_team.damage.cmp(&a.damage))
                .then_with(|| a.deaths.cmp(&b_team.deaths))
                .then_with(|| a.team.cmp(&b_team.team))
        } else {
            b_team
                .alive
                .cmp(&a.alive)
                .then_with(|| b_team.kills.cmp(&a.kills))
                .then_with(|| b_team.damage.cmp(&a.damage))
                .then_with(|| a.team.cmp(&b_team.team))
        }
    });
    teams
}

pub fn handle_match_result_input(
    b: &crate::editor::combat::Battle,
    state: &mut ResultScreenState,
    pointer: Vec2,
    click: bool,
    wheel_y: f32,
) -> bool {
    let teams = ranked_teams(b);
    if teams.is_empty() {
        return false;
    }
    let selected_idx = state
        .selected_team
        .and_then(|t| teams.iter().position(|g| g.team == t))
        .unwrap_or(0);
    state.selected_team = Some(teams[selected_idx].team);

    let max_team_scroll = teams.len().saturating_sub(RESULT_TEAM_ROWS);
    state.team_scroll = state.team_scroll.min(max_team_scroll);
    let max_member_scroll = teams[selected_idx]
        .members
        .len()
        .saturating_sub(RESULT_MEMBER_ROWS);
    state.member_scroll = state.member_scroll.min(max_member_scroll);

    if wheel_y.abs() > 0.01 {
        let up = wheel_y > 0.01;
        if RESULT_LEFT_PANEL.contains(pointer) {
            if up {
                state.team_scroll = state.team_scroll.saturating_sub(1);
            } else {
                state.team_scroll = (state.team_scroll + 1).min(max_team_scroll);
            }
        } else if RESULT_RIGHT_PANEL.contains(pointer) {
            if up {
                state.member_scroll = state.member_scroll.saturating_sub(1);
            } else {
                state.member_scroll = (state.member_scroll + 1).min(max_member_scroll);
            }
        }
    }

    if click {
        for (vis_idx, t) in teams
            .iter()
            .skip(state.team_scroll)
            .take(RESULT_TEAM_ROWS)
            .enumerate()
        {
            if result_team_row_rect(vis_idx).contains(pointer) {
                state.selected_team = Some(t.team);
                state.member_scroll = 0;
                return true;
            }
        }
    }
    false
}

fn match_result(
    b: &crate::editor::combat::Battle,
    weapons: &WeaponSprites,
    lang: Language,
    pointer: Vec2,
    result_ui: ResultScreenState,
) {
    let tr = |en, zh| lang.text(en, zh);
    let teams = ranked_teams(b);
    let win_team = if b.rules.battle().elimination {
        b.winning_team()
    } else {
        b.winning_team().or_else(|| teams.first().map(|t| t.team))
    };
    let dm = b.is_deathmatch();
    let is_cp = b.rules.play_mode == PlayMode::ControlPoint;
    let solo_defeat = b.rules.battle().elimination
        && b.survivors() == 0
        && b.survival.as_ref().is_some_and(|s| s.players == 1);
    let title = if solo_defeat {
        let reason = b
            .stats
            .first()
            .and_then(|s| s.environment)
            .and_then(|(cause, _)| environment_label(cause, lang));
        match reason {
            Some(r) => format!("{} · {r}", tr("Survival Failed", "生存失败")),
            None => tr("Survival Failed", "生存失败").to_owned(),
        }
    } else {
        match win_team.and_then(|wt| teams.iter().find(|t| t.team == wt)) {
            Some(wt) if wt.members.len() > 1 => {
                format!(
                    "{} {} {}",
                    tr("Team", "阵营"),
                    wt.team + 1,
                    tr("wins", "获胜")
                )
            }
            Some(wt) => {
                let solo_name = fighter_display_name(b, wt.members[0], lang);
                format!(
                    "{}{} · {} {}",
                    tr("T", "阵营"),
                    wt.team + 1,
                    solo_name,
                    tr("wins", "获胜")
                )
            }
            None => tr("Draw", "平局").to_owned(),
        }
    };

    rect(0., 0., WIDTH, HEIGHT, color_u8!(10, 14, 20, 205));
    let modal = Rect::new(17., 13., 446., 244.);
    draw_flat_panel(modal, SURFACE_1, BORDER_SUBTLE);
    if let Some(wt) = win_team {
        let wc = crate::editor::team_color(wt);
        rect(modal.x, modal.y, modal.w, 2., wc);
    }

    let seconds = b.time as u32;
    let duration = if is_cp {
        format!(
            "{}1 {:.0} : {}2 {:.0}  {:02}:{:02}",
            tr("T", "阵营"),
            b.team_scores[0],
            tr("T", "阵营"),
            b.team_scores[1],
            seconds / 60,
            seconds % 60
        )
    } else if dm {
        let top_k = teams.first().map_or(0, |t| t.kills);
        format!(
            "{} {}/{}  {:02}:{:02}",
            tr("Top Team", "榜首团队"),
            top_k,
            b.config.target_kills,
            seconds / 60,
            seconds % 60
        )
    } else {
        format!(
            "{} {:02}:{:02}",
            tr("Time", "用时"),
            seconds / 60,
            seconds % 60
        )
    };
    let dur_w = width(&duration, 1.);
    let title_max_w = (452. - dur_w - 36.).max(140.);
    let title_scale = (title_max_w / width(&title, 1.).max(1.)).clamp(0.75, 1.55);
    label_shadow(
        &title,
        26.,
        20. + (1.55 - title_scale) * 4.0,
        title_scale,
        IVORY,
    );
    label(&duration, 452. - dur_w, 25., 1., TEXT_SECONDARY);
    rect(24., 45., 432., 1., BORDER_SUBTLE);

    // Left Column: Team Standings
    draw_flat_panel(RESULT_LEFT_PANEL, SURFACE_0, BORDER_SUBTLE);
    for (x, hdr) in [
        (28., tr("Rank", "排名")),
        (50., tr("Team", "团队")),
        (146., if dm { tr("K/D", "击杀/阵亡") } else { tr("KOs", "击败") }),
        (188., tr("DMG", "伤害")),
    ] {
        label_shadow(hdr, x, 53., 0.78, MUTED);
    }

    let selected_idx = result_ui
        .selected_team
        .and_then(|t| teams.iter().position(|g| g.team == t))
        .unwrap_or(0);
    let team_scroll = result_ui
        .team_scroll
        .min(teams.len().saturating_sub(RESULT_TEAM_ROWS));

    for (vis_idx, (rank_idx, t)) in teams
        .iter()
        .enumerate()
        .skip(team_scroll)
        .take(RESULT_TEAM_ROWS)
        .enumerate()
    {
        let r = result_team_row_rect(vis_idx);
        let is_sel = rank_idx == selected_idx;
        let is_win = win_team == Some(t.team);
        let hover = r.contains(pointer);
        let team_col = crate::editor::team_color(t.team);
        if is_sel {
            draw_flat_panel(r, SURFACE_HOVER, ACCENT_GOLD);
        } else if hover {
            draw_flat_panel(r, SURFACE_HOVER, BORDER_ACTIVE);
        } else if is_win {
            draw_rectangle(r.x, r.y, r.w, r.h, SURFACE_2);
        } else {
            draw_rectangle(
                r.x,
                r.y,
                r.w,
                r.h,
                if vis_idx.is_multiple_of(2) {
                    SURFACE_1
                } else {
                    SURFACE_0
                },
            );
        }
        rect(r.x + 1., r.y + 2., 2.5, r.h - 4., team_col);
        let rank_str = if solo_defeat {
            tr("KIA", "阵亡").to_owned()
        } else {
            format!("#{}", rank_idx + 1)
        };
        label_shadow(
            &rank_str,
            r.x + 6.,
            r.y + 4.,
            0.78,
            if solo_defeat {
                CORAL
            } else if rank_idx == 0 {
                GOLD
            } else {
                team_col
            },
        );
        let team_lbl = if t.members.len() > 1 {
            format!(
                "{} {} ({}{})",
                tr("Team", "阵营"),
                t.team + 1,
                t.members.len(),
                tr("P", "人")
            )
        } else if let Some(&solo) = t.members.first() {
            let reason = b.stats[solo].environment.and_then(|(cause,_)| environment_label(cause, lang));
            let mut name = format!("T{} {}", t.team + 1, fighter_display_name(b, solo, lang));
            if let Some(label) = reason { name.push_str(&format!(" · {label}")); }
            name
        } else {
            format!("{} {}", tr("Team", "阵营"), t.team + 1)
        };
        let t_scale = (92. / width(&team_lbl, 1.).max(1.)).min(0.76);
        let th = crate::pixel_text::height(&team_lbl, t_scale);
        label_shadow(
            &team_lbl,
            r.x + 24.,
            r.center().y - th * 0.5,
            t_scale,
            if is_sel { GOLD } else { IVORY },
        );

        let kd_str = if dm {
            format!("{}/{}", t.kills, t.deaths)
        } else {
            t.kills.to_string()
        };
        let kd_scale = (36. / width(&kd_str, 1.).max(1.)).min(0.78);
        label_shadow(&kd_str, 146., r.y + 4.5, kd_scale, IVORY);

        let dmg_str = damage_text(t.damage);
        let dmg_scale = (34. / width(&dmg_str, 1.).max(1.)).min(0.78);
        label_shadow(&dmg_str, 188., r.y + 4.5, dmg_scale, IVORY);
    }

    let left_hint = if teams.len() > RESULT_TEAM_ROWS {
        let start = team_scroll + 1;
        let end = (team_scroll + RESULT_TEAM_ROWS).min(teams.len());
        match lang {
            Language::English => format!("Wheel {start}-{end}/{} · Click team for details", teams.len()),
            Language::SimplifiedChinese => format!("滚轮 {start}-{end}/{} · 点击团队查详情", teams.len()),
        }
    } else {
        tr("Click a team to inspect squad members", "点击任意团队查看队内成员详情").to_owned()
    };
    let lh_scale = (194. / width(&left_hint, 1.).max(1.)).min(0.56);
    label(&left_hint, 29., 216., lh_scale, MUTED);

    // Right Column: Selected Team Internal Breakdown
    if let Some(sel) = teams.get(selected_idx) {
        let sel_col = crate::editor::team_color(sel.team);
        draw_rectangle(
            RESULT_RIGHT_PANEL.x,
            RESULT_RIGHT_PANEL.y,
            RESULT_RIGHT_PANEL.w,
            RESULT_RIGHT_PANEL.h,
            SURFACE_0,
        );
        draw_hairline_rect(RESULT_RIGHT_PANEL, with_alpha(sel_col, 0.72));
        draw_hgrad_rect(
            Rect::new(235., 51., 220., 24.),
            with_alpha(sel_col, 0.22),
            color_u8!(18, 28, 40, 235),
        );
        rect(235., 51., 3., 24., sel_col);
        let detail_head = format!(
            "{} {} · {} ({}{})",
            tr("Team", "阵营"),
            sel.team + 1,
            tr("Squad Details", "队内成员详情"),
            sel.members.len(),
            tr("P", "人")
        );
        let dh_scale = (206. / width(&detail_head, 1.).max(1.)).min(0.80);
        label_shadow(&detail_head, 242., 53., dh_scale, sel_col);

        let sum_line = if is_cp {
            format!(
                "{} #{}  ·  {} {:.0}  ·  K/D {}/{}  ·  {} {}",
                tr("Rank", "排名"),
                selected_idx + 1,
                tr("Score", "得分"),
                sel.cp_score,
                sel.kills,
                sel.deaths,
                tr("DMG", "伤害"),
                damage_text(sel.damage)
            )
        } else if dm {
            format!(
                "{} #{}  ·  {} {}/{}  ·  {} {}",
                tr("Rank", "排名"),
                selected_idx + 1,
                tr("Team K/D", "全队K/D"),
                sel.kills,
                sel.deaths,
                tr("DMG", "总伤害"),
                damage_text(sel.damage)
            )
        } else {
            format!(
                "{} #{}  ·  {} {}/{}  ·  {} {}  ·  {} {}",
                tr("Rank", "排名"),
                selected_idx + 1,
                tr("Alive", "存活"),
                sel.alive,
                sel.members.len(),
                tr("KOs", "击败"),
                sel.kills,
                tr("DMG", "总伤害"),
                damage_text(sel.damage)
            )
        };
        let sl_scale = (206. / width(&sum_line, 1.).max(1.)).min(0.62);
        label_shadow(&sum_line, 242., 65., sl_scale, IVORY);

        for (x, hdr) in [
            (240., tr("Member", "成员")),
            (338., if sel.members.iter().all(|&slot| b.stats[slot].environment.is_some()) {
                tr("Cause", "死因")
            } else {
                tr("Weapon", "武器")
            }),
            (380., if dm { tr("K/D", "击杀/阵亡") } else { tr("KOs", "击败") }),
            (418., tr("DMG", "伤害")),
        ] {
            label_shadow(hdr, x, 79., 0.72, MUTED);
        }

        let member_scroll = result_ui
            .member_scroll
            .min(sel.members.len().saturating_sub(RESULT_MEMBER_ROWS));
        let team_dmg_denom = sel.damage.max(1) as f32;
        for (vis_idx, (local_rank, &slot_idx)) in sel
            .members
            .iter()
            .enumerate()
            .skip(member_scroll)
            .take(RESULT_MEMBER_ROWS)
            .enumerate()
        {
            let Some(f) = b.fighters[slot_idx].as_ref() else {
                continue;
            };
            let ry = 90. + vis_idx as f32 * 16.0;
            if local_rank == 0 {
                draw_hgrad_rect(
                    Rect::new(236., ry - 1., 218., 14.5),
                    Color::new(1.0, 0.80, 0.44, 0.14),
                    color_u8!(22, 32, 44, 210),
                );
            } else if vis_idx.is_multiple_of(2) {
                rect(236., ry - 1., 218., 14.5, color_u8!(15, 22, 32, 180));
            }
            let accent = fighter_accent(b, slot_idx);
            rect(237., ry, 2., 11.5, accent);
            let lr_str = format!("{}", local_rank + 1);
            label_shadow(
                &lr_str,
                242.,
                ry + 2.5,
                0.70,
                if local_rank == 0 { GOLD } else { MUTED },
            );
            let mname = fighter_display_name(b, slot_idx, lang);
            let m_scale = (82. / width(&mname, 1.).max(1.)).min(0.74);
            let mh = crate::pixel_text::height(&mname, m_scale);
            label_shadow(
                &mname,
                252.,
                ry + (11.5 - mh) * 0.5,
                m_scale,
                if local_rank == 0 { GOLD } else { IVORY },
            );
            if let Some((cause,_)) = b.stats[slot_idx].environment
                && let Some(label) = environment_label(cause, lang) {
                label_shadow(label, 333., ry + 2., 0.65, AQUA);
            } else if f.loadout.active_weapon().is_some() {
                weapons.draw_silhouette(f.slot.weapon, vec2(349., ry + 4.5), IVORY);
            }
            let st = b.stats[slot_idx];
            let mkd = if dm {
                format!("{}/{}", st.eliminations, st.deaths)
            } else {
                st.eliminations.to_string()
            };
            let mkd_scale = (34. / width(&mkd, 1.).max(1.)).min(0.74);
            label_shadow(&mkd, 380., ry + 2.5, mkd_scale, IVORY);

            let mdmg = damage_text(u64::from(st.damage));
            let mdmg_scale = (34. / width(&mdmg, 1.).max(1.)).min(0.74);
            label_shadow(&mdmg, 418., ry + 2.5, mdmg_scale, IVORY);

            let share_f = (st.damage as f32 / team_dmg_denom).clamp(0.0, 1.0);
            rect(240., ry + 12.2, 212., 1.2, color_u8!(20, 28, 36, 255));
            if share_f > 0.005 {
                draw_hgrad_rect(
                    Rect::new(240., ry + 12.2, 212. * share_f, 1.2),
                    with_alpha(sel_col, 0.35),
                    with_alpha(sel_col, 0.90),
                );
            }
        }
        if sel.members.len() > RESULT_MEMBER_ROWS {
            let start = member_scroll + 1;
            let end = (member_scroll + RESULT_MEMBER_ROWS).min(sel.members.len());
            let rh = match lang {
                Language::English => format!("Wheel {start}-{end}/{} members", sel.members.len()),
                Language::SimplifiedChinese => format!("滚轮翻页 {start}-{end}/{} 名成员", sel.members.len()),
            };
            let rhs = (204. / width(&rh, 1.).max(1.)).min(0.54);
            label(&rh, 240., 217., rhs, MUTED);
        }
    }

    // Online renders its own return-to-room and leave actions.
    if b.server_authoritative {
        return;
    }
    crate::title::button(
        EDIT_DEPLOYMENT,
        if b.rules.battle().elimination {
            tr("Main menu", "返回主菜单")
        } else {
            tr("Edit deployment", "返回布置")
        },
        pointer,
        false,
        true,
    );
    crate::title::button(
        REMATCH,
        tr("Enter / Rematch", "回车 / 再来一局"),
        pointer,
        true,
        true,
    );
}

fn overlay(title: &str, subtitle: &str, button: &str, color: Color) {
    rect(0.0, 0.0, WIDTH, HEIGHT, color_u8!(10, 14, 20, 196));
    draw_flat_panel(Rect::new(115.0, 84.0, 250.0, 107.0), SURFACE_1, BORDER_SUBTLE);
    rect(115.0, 84.0, 250.0, 2.0, color);
    diamond(240.0, 100.0, 4, color);
    center_label(title, 113.0, 2.0, TEXT_PRIMARY);
    center_label(subtitle, 138.0, 1.0, TEXT_SECONDARY);
    let w = width(button, 1.0) + 18.0;
    rect((WIDTH - w) * 0.5, 158.0, w, 17.0, color);
    center_label(button, 163.0, 1.0, SURFACE_0);
}

#[derive(Clone, Copy)]
enum ReticleActionIcon {
    Reload,
    Med(crate::inventory::Medicine),
    Grenade(GrenadeKind),
}

/// Adaptive 16x16 action icon badge placed beside the reticle progress ring.
/// Anchors to the RIGHT by default and only flips LEFT near the right screen edge (8px hysteresis).
fn draw_reticle_action_badge(
    point: Vec2,
    accent: Color,
    icon: ReticleActionIcon,
    time: f32,
    remaining_secs: Option<f32>,
    lit: bool,
) {
    thread_local! {
        static FLIPPED_LEFT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    let badge_size = 16.0;
    let right_x = point.x + 12.0;
    let mut flipped = FLIPPED_LEFT.get();
    if flipped {
        if right_x + badge_size < WIDTH - 12.0 {
            flipped = false;
        }
    } else if right_x + badge_size > WIDTH - 4.0 {
        flipped = true;
    }
    FLIPPED_LEFT.set(flipped);

    let raw_bx = if flipped {
        point.x - 12.0 - badge_size
    } else {
        right_x
    };
    let bx = raw_bx.clamp(4.0, WIDTH - badge_size - 4.0).round();
    let by = (point.y - badge_size * 0.5)
        .clamp(4.0, HEIGHT - badge_size - 10.0)
        .round();
    let badge = Rect::new(bx, by, badge_size, badge_size);
    draw_rectangle(badge.x, badge.y, badge.w, badge.h, color_u8!(20, 25, 32, 232));
    draw_hairline_rect(badge, accent);

    let center = badge.center().round();
    match icon {
        ReticleActionIcon::Reload => {
            // Crisp pixel-art ammo clip + tiny top feed indicator.
            rect(center.x - 2.0, center.y - 4.0, 4.0, 8.0, TEXT_PRIMARY);
            rect(center.x - 1.0, center.y - 3.0, 2.0, 2.0, ACCENT_GOLD);
            rect(center.x - 1.0, center.y, 2.0, 1.0, SURFACE_0);
            rect(center.x - 3.0, center.y + 3.0, 6.0, 1.0, ACCENT_GOLD);
        }
        ReticleActionIcon::Med(med) => {
            crate::inventory_ui::medical_icon_sized(center, med, 12.0);
        }
        ReticleActionIcon::Grenade(kind) => {
            draw_grenade_icon(kind, center, lit, time);
        }
    }
    if let Some(secs) = remaining_secs {
        let txt = format!("{secs:.1}s");
        let sc = 0.48;
        let tw = width(&txt, sc);
        outlined_label(
            &txt,
            (badge.x + (badge.w - tw) * 0.5).round(),
            (badge.bottom() + 1.0).round(),
            sc,
            accent,
        );
    }
}

fn reticle_arc(point: Vec2, progress: f32, color: Color) {
    let center = point.round();
    let radius = 8.0;
    draw_ellipse_lines(center.x, center.y, radius, radius, 0.0, 3.0, INK);
    draw_ellipse_lines(center.x, center.y, radius, radius, 0.0, 1.0, MUTED);
    let segments = (progress.clamp(0.0, 1.0) * 32.0).ceil() as usize;
    let mut last = center - Vec2::Y * radius;
    for segment in 1..=segments {
        let fraction = progress.clamp(0.0, 1.0) * segment as f32 / segments as f32;
        let angle = std::f32::consts::TAU * fraction - std::f32::consts::FRAC_PI_2;
        let point = center + Vec2::from_angle(angle) * radius;
        if point.distance_squared(last) > 0.0001 {
            draw_line(last.x, last.y, point.x, point.y, 2.0, color);
        }
        last = point;
    }
}

fn spread_arc(center: Vec2, forward: Vec2, spread: f32, color: Color) {
    let radius = forward.length();
    let length = radius * spread;
    let midpoint = center + forward;
    if length < 1.0 {
        draw_rectangle(midpoint.x.floor(), midpoint.y.floor(), 1., 1., color);
        return;
    }
    let segments = ((length / 6.0).ceil() as usize).max(2);
    let point_at = |i: usize| {
        let angle = spread * (i as f32 / segments as f32 - 0.5);
        center + forward.rotate(Vec2::from_angle(angle))
    };
    for (width, ink) in [(2.5, INK), (1.25, color)] {
        let mut previous = point_at(0);
        for i in 1..=segments {
            let point = point_at(i);
            draw_line(previous.x, previous.y, point.x, point.y, width, ink);
            previous = point;
        }
    }
}

pub fn mode_icon(x: f32, y: f32, mode: crate::gun_settings::FireMode, fill: Color, ink: Color) {
    // Crisp 1px INK outline around the bullet silhouette for snow readability.
    rect(x - 1., y, 4., 11., INK);
    rect(x + 2., y, 14., 11., INK);
    rect(x + 15., y + 1., 4., 9., INK);
    rect(x + 18., y + 2., 3., 7., INK);
    rect(x + 20., y + 4., 2., 3., INK);
    rect(x, y + 1., 2., 9., fill);
    rect(x + 3., y + 1., 12., 9., fill);
    rect(x + 15., y + 2., 3., 7., fill);
    rect(x + 18., y + 3., 2., 5., fill);
    rect(x + 20., y + 5., 1., 1., fill);
    label(mode.letter(), x + 6., y + 2., 1., ink);
}

fn draw_box_magazine(center: Vec2, axis: Vec2, pistol: bool, opacity: f32) {
    let (half, thick) = if pistol { (2.5, 3.) } else { (3., 5.) };
    let a = center - axis * half;
    let b = center + axis * half;
    let rim = vec2(-axis.y, axis.x) * (thick * 0.45);
    draw_line(a.x, a.y, b.x, b.y, thick + 2., Color { a: opacity, ..INK });
    draw_line(
        a.x,
        a.y,
        b.x,
        b.y,
        thick,
        Color {
            a: opacity,
            ..MUTED
        },
    );
    draw_line(
        b.x - rim.x,
        b.y - rim.y,
        b.x + rim.x,
        b.y + rim.y,
        2.,
        Color {
            a: opacity,
            ..IVORY
        },
    );
}

fn draw_reload_motion(origin: Vec2, pose: HeldPose, left: bool, group: &str, t: f32, single: bool) {
    let forward = pose.direction;
    let down = vec2(-forward.y, forward.x) * if left { -1. } else { 1. };
    let grip = origin + pose.offset;
    let pistol = group == "pistols";
    let breech = grip + forward * (if pistol { 0. } else { 4. });
    let segment = |a: Vec2, b: Vec2, size, color| draw_line(a.x, a.y, b.x, b.y, size, color);
    let smooth = |v: f32| {
        let x = v.clamp(0., 1.);
        x * x * (3. - 2. * x)
    };
    if single {
        let from = if group == "snipers" { -down } else { down };
        let slot = breech + from * 2.;
        let entry = slot + from * 9. - forward * 4.;
        let round = entry.lerp(slot, smooth((t - 0.22) / 0.55));
        if (0.16..0.79).contains(&t) {
            let tail = round - forward * 3.;
            segment(tail, round + forward * 2., 3.4, INK);
            segment(
                tail,
                round + forward,
                1.9,
                if group == "shotguns" { CORAL } else { GOLD },
            );
            segment(round, round + forward * 2., 1.3, IVORY);
        }
    } else {
        let slot = breech + down * (if pistol { 2.5 } else { 1.5 });
        if (0.43..0.76).contains(&t) {
            let fresh = origin - forward * 2. + down * 7.;
            let magazine = fresh.lerp(slot, smooth((t - 0.43) / 0.33));
            let half = if pistol { 2.5 } else { 3. };
            draw_box_magazine(magazine + down * half, down, pistol, 1.);
        }
    }
}

fn firearm_crosshair(point: Vec2) {
    let Vec2 { x, y } = point.round();
    for (dx, dy, w, h) in [
        (-6., 0., 3., 1.),
        (4., 0., 3., 1.),
        (0., -6., 1., 3.),
        (0., 4., 1., 3.),
    ] {
        rect(x + dx - 1., y + dy - 1., w + 2., h + 2., INK);
        rect(x + dx, y + dy, w, h, IVORY);
    }
    rect(x, y, 1., 1., IVORY);
}

fn crosshair(point: Vec2) {
    let Vec2 { x, y } = point.round();
    for (dx, dy, w, h) in [
        (-6.0, 0.0, 4.0, 1.0),
        (3.0, 0.0, 4.0, 1.0),
        (0.0, -6.0, 1.0, 4.0),
        (0.0, 3.0, 1.0, 4.0),
    ] {
        rect(x + dx + 1.0, y + dy + 1.0, w, h, INK);
        rect(x + dx, y + dy, w, h, AQUA);
    }
}

fn draw_hit_marker(point: Vec2, marker: HitMarker) {
    let progress = (marker.age / marker.ttl).clamp(0.0, 1.0);
    let alpha = if progress < 0.55 {
        1.0
    } else {
        (1.0 - (progress - 0.55) / 0.45).clamp(0.0, 1.0)
    };
    if alpha <= 0.01 {
        return;
    }
    let kick = (1.0 - progress).powf(2.0) * if marker.kill { 3.5 } else { 2.4 };
    let inner = (if marker.kill { 3.5 } else { 2.8 }) + kick;
    let outer = (if marker.kill { 9.0 } else { 6.6 }) + kick;
    let thick = if marker.kill { 1.8 } else { 1.2 };
    let main_col = if marker.kill {
        Color::new(1.0, 0.23, 0.27, alpha)
    } else {
        Color { a: alpha, ..IVORY }
    };
    let outline_col = Color {
        a: alpha * 0.85,
        ..INK
    };
    let center = point.round();
    for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let dir = vec2(sx, sy) * std::f32::consts::FRAC_1_SQRT_2;
        let a = center + dir * inner;
        let b = center + dir * outer;
        draw_line(a.x, a.y, b.x, b.y, thick + 1.6, outline_col);
        draw_line(a.x, a.y, b.x, b.y, thick, main_col);
    }
}

fn draw_kill_banner(
    banner: KillBanner,
    battle: Option<&crate::editor::combat::Battle>,
    language: Language,
) {
    let pop = (banner.age / 0.10).clamp(0.0, 1.0);
    let slide_y = (1.0 - pop).powf(2.0) * 4.0;
    let alpha = if banner.age < 0.06 {
        (banner.age / 0.06).clamp(0.0, 1.0)
    } else if banner.age > banner.ttl - 0.45 {
        ((banner.ttl - banner.age) / 0.45).clamp(0.0, 1.0)
    } else {
        1.0
    };
    if alpha <= 0.01 {
        return;
    }

    let victim_name: String = match banner.victim {
        KillVictim::Fighter(i) => battle.map_or_else(
            || crate::editor::IDS[i].to_owned(),
            |b| fighter_display_name(b, i, language),
        ),
        KillVictim::Enemy(EnemyKind::Skitter) => language.text("SKITTER", "突袭者").to_owned(),
        KillVictim::Enemy(EnemyKind::Sentinel) => language.text("SENTINEL", "哨兵").to_owned(),
    };
    let prefix = language.text("YOU KILLED ", "你淘汰了 ");
    let prefix_w = width(prefix, 1.0);
    let victim_w = width(&victim_name, 1.0);
    let row1_scale = (420.0 / (prefix_w + victim_w).max(1.0)).clamp(0.55, 1.0);
    let prefix_sw = width(prefix, row1_scale);
    let victim_sw = width(&victim_name, row1_scale);
    let row1_w = prefix_sw + victim_sw;

    let sub = if banner.streak >= 2 {
        format!(
            "{} {}  ·  {} {}",
            banner.total_kills,
            language.text("KILLS", "击杀"),
            banner.streak,
            language.text("STREAK", "连杀")
        )
    } else if banner.total_kills == 1 {
        language.text("1 KILL", "1 击杀").to_owned()
    } else {
        format!("{} {}", banner.total_kills, language.text("KILLS", "击杀"))
    };
    let sub_w = width(&sub, 0.95);

    let cx = (WIDTH * 0.5).round();
    let y = (HEIGHT - 46.0 + slide_y).round();

    let row1_x = (cx - row1_w * 0.5).round();
    outlined_label(prefix, row1_x, y, row1_scale, Color { a: alpha, ..IVORY });
    outlined_label(
        &victim_name,
        row1_x + prefix_sw,
        y,
        row1_scale,
        Color::new(1.0, 0.34, 0.34, alpha),
    );

    let row2_x = (cx - sub_w * 0.5).round();
    outlined_label(&sub, row2_x, y + 12.0, 0.95, Color { a: alpha, ..GOLD });
}

fn center_label(text: &str, y: f32, scale: f32, color: Color) {
    label(
        text,
        ((WIDTH - width(text, scale)) * 0.5).round(),
        y,
        scale,
        color,
    );
}

fn draw_grenade_icon(kind: GrenadeKind, pos: Vec2, lit: bool, time: f32) {
    let p = pos.round();
    rect(p.x - 2.0, p.y - 3.0, 5.0, 6.0, INK);
    match kind {
        GrenadeKind::Frag => {
            rect(p.x - 1.0, p.y - 2.0, 3.0, 4.0, color_u8!(88, 112, 72, 255));
            rect(p.x - 1.0, p.y - 1.0, 2.0, 2.0, color_u8!(143, 168, 108, 255));
            rect(p.x, p.y - 3.0, 2.0, 1.0, GOLD);
            if lit && ((time * 14.0) as u32).is_multiple_of(2) {
                rect(p.x, p.y - 2.0, 1.0, 1.0, CORAL);
            }
        }
        GrenadeKind::Smoke => {
            rect(p.x - 1.0, p.y - 2.0, 3.0, 4.0, color_u8!(78, 93, 108, 255));
            rect(p.x - 1.0, p.y, 3.0, 1.0, AQUA);
            rect(p.x - 1.0, p.y - 2.0, 3.0, 1.0, IVORY);
        }
        GrenadeKind::Incendiary => {
            rect(p.x - 1.0, p.y - 1.0, 3.0, 3.0, color_u8!(176, 54, 46, 255));
            rect(p.x, p.y - 2.0, 1.0, 1.0, GOLD);
            let wick = if lit && ((time * 16.0) as u32).is_multiple_of(2) {
                IVORY
            } else {
                color_u8!(255, 148, 48, 255)
            };
            rect(p.x, p.y - 3.0, 1.0, 1.0, wick);
        }
    }
}

fn draw_burning_fx(pos: Vec2, time: f32) {
    let p = pos.round();
    for k in 0..4 {
        let phase = time * 14.0 + k as f32 * 1.9 + pos.x * 0.1;
        let dx = (phase.cos() * 4.5).round();
        let rise = (phase.sin().abs() * 8.0).round();
        let fy = p.y - 6.0 - rise;
        rect(p.x + dx - 1.0, fy - 1.0, 3.0, 4.0, color_u8!(245, 86, 26, 220));
        rect(p.x + dx, fy, 1.0, 2.0, GOLD);
    }
}

fn draw_slot_entry_drop(
    weapons: &WeaponSprites,
    entry: SlotEntry,
    pos: Vec2,
    dir: Vec2,
    time: f32,
) {
    match entry.item {
        SlotItem::Weapon(kind) => weapons.display_kit(kind, entry.attachments, pos, dir),
        SlotItem::Throwable(gkind) => {
            let p = pos.round();
            rect(p.x - 5.0, p.y - 5.0, 10.0, 9.0, INK);
            rect(p.x - 4.0, p.y - 4.0, 8.0, 7.0, PANEL);
            draw_grenade_icon(gkind, p - Vec2::Y, false, time);
            if entry.count > 1 {
                let qty = format!("x{}", entry.count);
                outlined_label(&qty, p.x + 2.0, p.y - 7.0, 0.75, GOLD);
            }
        }
    }
}

pub(crate) fn draw_armor_vest_icon(pos: Vec2, height: f32, armor: ArmorState) {
    if !armor.is_intact() {
        return;
    }
    let ox = pos.x.round();
    let oy = pos.y.round();
    let h = height.round().max(6.0) as i32;
    let w = ((height * 0.85).round().max(6.0) as i32) | 1;
    let strap_rows = (h / 4).max(1);
    let strap_w = if w >= 9 { 2 } else { 1 };
    let body = |c: i32, r: i32| -> bool {
        if r < 1 || r > h - 2 || c < 1 || c > w - 2 {
            return false;
        }
        if r <= strap_rows {
            c <= strap_w || c >= w - 1 - strap_w
        } else if h >= 9 && r == strap_rows + 1 {
            c >= 2 && c <= w - 3
        } else {
            true
        }
    };

    let fill_col = match armor.level {
        ArmorLevel::None => return,
        ArmorLevel::Lv1 => color_u8!(198, 214, 226, 255),
        ArmorLevel::Lv2 => color_u8!(102, 198, 228, 255),
        ArmorLevel::Lv3 => color_u8!(242, 196, 98, 255),
    };
    let empty_col = color_u8!(26, 35, 46, 235);
    let body_top = 1;
    let body_bot = h - 2;
    let span = (body_bot - body_top + 1) as f32;
    let fill_rows = (span * armor.durability_ratio()).ceil() as i32;
    let fill_start = body_bot - fill_rows + 1;

    for r in 0..h {
        for c in 0..w {
            if body(c, r) {
                let color = if r >= fill_start { fill_col } else { empty_col };
                draw_rectangle(ox + c as f32, oy + r as f32, 1.0, 1.0, color);
            } else if body(c - 1, r) || body(c + 1, r) || body(c, r - 1) || body(c, r + 1) {
                draw_rectangle(ox + c as f32, oy + r as f32, 1.0, 1.0, INK);
            }
        }
    }

    let num_scale = if h >= 10 { 0.85 } else { 0.65 };
    let nx = ox + w as f32 - 2.0;
    let ny = oy + h as f32 - 4.0 * num_scale - 1.0;
    outlined_label(armor.level.short_label(), nx, ny, num_scale, IVORY);
}

fn draw_armor_stands(range: &TrainingRange, gear: &GearSprites, language: Language) {
    for stand in &range.armor_stands {
        let p = stand.pos.round();
        shadow(stand.pos, 10.0);
        rect(p.x - 9.0, p.y - 6.0, 18.0, 12.0, INK);
        rect(p.x - 8.0, p.y - 5.0, 16.0, 10.0, PANEL);
        draw_rectangle_lines(p.x - 8.0, p.y - 5.0, 16.0, 10.0, 1.0, EDGE);
        gear.draw_armor(stand.level, vec2(p.x, p.y), vec2(12.0, 10.0), WHITE);
        let short_name = match stand.level {
            ArmorLevel::None => "",
            ArmorLevel::Lv1 => language.text("LV1", "1级"),
            ArmorLevel::Lv2 => language.text("LV2", "2级"),
            ArmorLevel::Lv3 => language.text("LV3", "3级"),
        };
        label(
            short_name,
            p.x - width(short_name, 0.75) * 0.5,
            p.y + 7.0,
            0.75,
            IVORY,
        );
    }
}

fn draw_backpack_stands(range: &TrainingRange, gear: &GearSprites, language: Language) {
    for stand in &range.backpack_stands {
        let p = stand.pos.round();
        shadow(stand.pos, 10.0);
        rect(p.x - 10.0, p.y - 6.0, 20.0, 12.0, INK);
        rect(p.x - 9.0, p.y - 5.0, 18.0, 10.0, PANEL);
        draw_rectangle_lines(p.x - 9.0, p.y - 5.0, 18.0, 10.0, 1.0, EDGE);
        gear.draw_backpack(stand.kind, vec2(p.x, p.y), vec2(12.0, 10.0), WHITE);
        let short_name = stand.kind.short_name(language);
        label(
            short_name,
            p.x - width(short_name, 0.65) * 0.5,
            p.y + 7.0,
            0.65,
            IVORY,
        );
    }
}

fn draw_ammo_racks(range: &TrainingRange, gear: &GearSprites, language: Language) {
    for rack in &range.ammo_racks {
        let p = rack.pos.round();
        shadow(rack.pos, 9.0);
        rect(p.x - 10.0, p.y - 6.0, 20.0, 12.0, INK);
        rect(p.x - 9.0, p.y - 5.0, 18.0, 10.0, PANEL);
        draw_rectangle_lines(p.x - 9.0, p.y - 5.0, 18.0, 10.0, 1.0, rack.caliber.accent_color());
        gear.draw_ammo(rack.caliber, vec2(p.x, p.y), vec2(11.0, 10.0), WHITE);
        let short_name = rack.caliber.short_name(language);
        label(
            short_name,
            p.x - width(short_name, 0.60) * 0.5,
            p.y + 7.0,
            0.60,
            IVORY,
        );
    }
}

fn draw_attachment_stands(range: &TrainingRange, gear: &GearSprites, language: Language) {
    for stand in &range.attachment_stands {
        let p = stand.pos.round();
        shadow(stand.pos, 9.0);
        rect(p.x - 10.0, p.y - 6.0, 20.0, 12.0, INK);
        rect(p.x - 9.0, p.y - 5.0, 18.0, 10.0, PANEL);
        draw_rectangle_lines(p.x - 9.0, p.y - 5.0, 18.0, 10.0, 1.0, stand.kind.accent_color());
        gear.draw_attachment(stand.kind, vec2(p.x, p.y), vec2(11.0, 10.0), WHITE);
        let short_name = stand.kind.short_name(language);
        label(
            short_name,
            p.x - width(short_name, 0.60) * 0.5,
            p.y + 7.0,
            0.60,
            IVORY,
        );
    }
}

fn draw_grenade_racks(range: &TrainingRange, language: Language) {
    for rack in &range.grenade_racks {
        let p = rack.pos.round();
        shadow(rack.pos, 10.0);
        rect(p.x - 10.0, p.y - 6.0, 20.0, 12.0, INK);
        rect(p.x - 9.0, p.y - 5.0, 18.0, 10.0, PANEL);
        draw_rectangle_lines(p.x - 9.0, p.y - 5.0, 18.0, 10.0, 1.0, EDGE);
        draw_grenade_icon(rack.kind, vec2(p.x, p.y - 1.0), true, 0.0);
        let short_name = match rack.kind {
            GrenadeKind::Frag => language.text("FRAG", "手雷"),
            GrenadeKind::Smoke => language.text("SMK", "烟雾"),
            GrenadeKind::Incendiary => language.text("FIRE", "火焰"),
        };
        label(
            short_name,
            p.x - width(short_name, 0.75) * 0.5,
            p.y + 7.0,
            0.75,
            IVORY,
        );
    }
}

fn draw_fire_zones(grenades: &GrenadeWorld, vision_mask: Option<WorldVision<'_>>, time: f32) {
    for fz in &grenades.fires {
        for patch in &fz.patches {
            let alpha = (patch.remaining / 1.1).clamp(0., 1.);
            if !patch.active {
                continue;
            }
            if vision_mask.is_some_and(|v| !v.is_world_visible(patch.pos)) {
                continue;
            }
            let p = patch.pos.round();
            let r = patch.radius;
            let s = f32::from(patch.seed);
            draw_ellipse(
                p.x,
                p.y,
                r,
                r * 0.76,
                0.0,
                Color {
                    a: 0.34 * alpha,
                    ..color_u8!(185, 48, 22, 255)
                },
            );
            draw_ellipse(
                p.x,
                p.y,
                r * 0.68,
                r * 0.50,
                0.0,
                Color {
                    a: 0.45 * alpha,
                    ..color_u8!(245, 98, 28, 255)
                },
            );
            let wobble = (time * 12.0 + s * 0.7).sin();
            let h = 4.0 + 3.5 * (0.5 + 0.5 * wobble);
            let ox = ((s * 0.37).sin() * 2.5).round();
            rect(
                p.x + ox - 2.0,
                p.y - h,
                4.0,
                h,
                Color {
                    a: 0.88 * alpha,
                    ..color_u8!(242, 78, 24, 255)
                },
            );
            rect(
                p.x + ox - 1.0,
                p.y - h * 0.72,
                2.0,
                (h * 0.65).max(1.0),
                Color {
                    a: 0.94 * alpha,
                    ..GOLD
                },
            );
            if patch.seed.is_multiple_of(3) {
                let spark_y = p.y - h - 2.0 - ((time * 17.0 + s * 1.1) % 6.0);
                rect(
                    p.x + ox,
                    spark_y,
                    1.0,
                    1.0,
                    Color {
                        a: 0.85 * alpha,
                        ..IVORY
                    },
                );
            }
        }
    }
}

fn draw_active_grenades(grenades: &GrenadeWorld, vision_mask: Option<WorldVision<'_>>, time: f32) {
    for g in &grenades.active {
        if vision_mask.is_some_and(|v| !v.is_world_visible(g.pos)) {
            continue;
        }
        shadow(g.pos, (4.5 - g.height * 0.04).max(2.5));
        draw_grenade_icon(g.kind, g.pos - Vec2::Y * g.height, true, time);
    }
}

fn draw_blast_effects(grenades: &GrenadeWorld, vision_mask: Option<WorldVision<'_>>) {
    for b in &grenades.explosions {
        if vision_mask.is_some_and(|v| !v.is_world_visible(b.pos)) {
            continue;
        }
        let t = (1.0 - b.remaining / b.max_duration).clamp(0.0, 1.0);
        let fade = (1.0 - t).powi(2);
        let wave_r = b.radius * (0.25 + 0.78 * t);
        let p = b.pos.round();
        draw_circle_lines(
            p.x,
            p.y,
            wave_r,
            2.0,
            Color {
                a: 0.75 * fade,
                ..GOLD
            },
        );
        if t < 0.45 {
            let core_fade = 1.0 - t / 0.45;
            let core_r = b.radius * (0.15 + 0.42 * t);
            draw_circle(
                p.x,
                p.y,
                core_r,
                Color {
                    a: 0.65 * core_fade,
                    ..color_u8!(255, 140, 48, 255)
                },
            );
            draw_circle(
                p.x,
                p.y,
                core_r * 0.5,
                Color {
                    a: 0.90 * core_fade,
                    ..IVORY
                },
            );
        }
    }
}

fn draw_smoke_clouds(
    game: &Game,
    grenades: &GrenadeWorld,
    vision_mask: Option<WorldVision<'_>>,
    time: f32,
) {
    for sc in &grenades.smokes {
        let r = sc.current_radius();
        if r < 2.0 {
            continue;
        }
        let vis = vision_mask.is_none_or(|v| {
            v.can_see_wall_only(game, sc.pos)
                || [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y]
                    .into_iter()
                    .any(|d| v.can_see_wall_only(game, sc.pos + d * (r * 0.6)))
        });
        if !vis {
            continue;
        }
        let alpha = sc.opacity();
        let center = sc.pos.round();
        draw_grenade_icon(GrenadeKind::Smoke, center, true, time);
        let seed = sc.pos.x * 0.13 + sc.pos.y * 0.07;
        draw_circle(
            center.x,
            center.y,
            r * 0.96,
            Color {
                a: 0.56 * alpha,
                ..color_u8!(56, 68, 82, 255)
            },
        );
        for k in 0..12 {
            let angle = k as f32 * (std::f32::consts::TAU / 12.0)
                + time * (0.18 + 0.04 * (k % 3) as f32)
                + seed;
            let ring = if k < 4 { 0.25 } else { 0.56 };
            let off = Vec2::from_angle(angle) * (r * ring);
            let puff_pos = (sc.pos + off).round();
            let puff_r = r * (0.34 + 0.07 * ((time * 2.1 + k as f32).sin()));
            draw_circle(
                puff_pos.x,
                puff_pos.y,
                puff_r,
                Color {
                    a: 0.78 * alpha,
                    ..color_u8!(132, 146, 158, 255)
                },
            );
            draw_circle(
                puff_pos.x - 2.0,
                puff_pos.y - 3.0,
                puff_r * 0.62,
                Color {
                    a: 0.70 * alpha,
                    ..color_u8!(188, 200, 210, 255)
                },
            );
        }
        draw_circle(
            center.x,
            center.y - 2.0,
            r * 0.44,
            Color {
                a: 0.72 * alpha,
                ..color_u8!(198, 210, 218, 255)
            },
        );
    }
}

fn draw_grenade_preview(game: &Game, kind: GrenadeKind, target: Vec2) {
    let preview = crate::grenade::predict_arc(kind, game.player.pos, target, game.live_map());
    let accent = kind.accent_color();
    for pt in preview.points.iter().skip(1) {
        let sp = pt.round();
        rect(sp.x - 1.0, sp.y - 1.0, 3.0, 3.0, INK);
        rect(sp.x, sp.y, 1.0, 1.0, accent);
    }
    let lp = preview.landing.round();
    diamond(lp.x, lp.y, 2, INK);
    diamond(lp.x, lp.y, 1, accent);
}

fn draw_throwable_silhouette(kind: GrenadeKind, center: Vec2, scale: f32, tint: Color) {
    let r = |dx: f32, dy: f32, w: f32, h: f32| {
        rect(
            (center.x + dx * scale).round(),
            (center.y + dy * scale).round(),
            (w * scale).round().max(1.0),
            (h * scale).round().max(1.0),
            tint,
        );
    };
    match kind {
        GrenadeKind::Frag => {
            r(-3.0, -2.0, 6.0, 6.0);
            r(-2.0, -3.0, 4.0, 8.0);
            r(-4.0, -1.0, 8.0, 4.0);
            r(-1.0, -5.0, 2.0, 2.0);
            r(1.0, -5.0, 2.0, 3.0);
            r(-3.0, -6.0, 2.0, 2.0);
        }
        GrenadeKind::Smoke => {
            r(-2.5, -4.0, 5.0, 9.0);
            r(-1.5, -6.0, 3.0, 2.0);
            r(-3.5, -5.5, 2.0, 2.0);
        }
        GrenadeKind::Incendiary => {
            r(-3.0, -1.0, 6.0, 6.0);
            r(-2.0, -3.0, 4.0, 2.0);
            r(-1.0, -5.0, 2.0, 2.0);
            r(-1.0, -8.0, 2.0, 2.0);
            r(0.0, -9.0, 1.5, 2.0);
        }
    }
}

pub(crate) fn draw_throwable_silhouette_outlined(
    kind: GrenadeKind,
    center: Vec2,
    scale: f32,
    outline: Color,
    fill: Color,
) {
    for dir in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
        draw_throwable_silhouette(kind, center + dir, scale, outline);
    }
    draw_throwable_silhouette(kind, center, scale, fill);
}

fn draw_loadout_hud(
    game: &Game,
    weapons: &WeaponSprites,
    _language: Language,
    y: f32,
) {
    let player = &game.player;
    let active_idx = player.loadout.active.min(crate::grenade::COMBAT_SLOTS - 1);
    let main_entry = player.loadout.slot(active_idx);
    let off_entries: Vec<SlotEntry> = (0..crate::grenade::COMBAT_SLOTS)
        .filter(|&i| i != active_idx)
        .filter_map(|i| player.loadout.slot(i))
        .collect();
    if main_entry.is_none() && off_entries.is_empty() {
        return;
    }

    let right_edge = WIDTH - 8.0;
    let big_scale = 2.0;
    let sub_scale = 1.0;
    let big_y = y + 4.0;
    let sub_y = big_y + 14.0 - 7.0;

    let firearm = main_entry.and_then(|entry| match entry.item {
        SlotItem::Weapon(k) if k.magazine_fed() => Some((
            player.carbine.rounds(),
            player.carbine.reserve,
            player.carbine.fire_control.mode(),
            player.carbine.reload_progress(),
        )),
        SlotItem::Weapon(WeaponKind::Shotgun) => Some((
            player.shotgun.rounds,
            player.shotgun.reserve,
            player.shotgun.fire_control.mode(),
            player.shotgun.reload_progress(),
        )),
        SlotItem::Weapon(WeaponKind::Crossbow) => Some((
            player.crossbow.ammo_in_rail(),
            player.crossbow.reserve,
            player.crossbow.fire_control.mode(),
            player.crossbow.reload_progress(),
        )),
        _ => None,
    });

    let throwable_count = main_entry.and_then(|entry| match entry.item {
        SlotItem::Throwable(_) => Some(entry.count),
        SlotItem::Weapon(_) => None,
    });

    let firearm_layout = firearm.map(|(rounds, total, mode, reload)| {
        let big_txt = rounds.to_string();
        let sub_txt = match total {
            Some(rem) => format!("/{rem}"),
            None => "/∞".to_owned(),
        };
        let sub_x = right_edge - width(&sub_txt, sub_scale);
        let big_x = sub_x - 2.0 - width(&big_txt, big_scale);
        (rounds, total, mode, reload, big_txt, sub_txt, big_x, sub_x)
    });

    let throwable_layout = throwable_count.map(|count| {
        let txt = count.to_string();
        let big_x = right_edge - width(&txt, big_scale);
        (txt, big_x)
    });

    let main_bounds = vec2(44.0, 15.0);
    let off_bounds = vec2(26.0, 9.0);
    // Fixed horizontal anchor so switching weapons/throwables or changing digit widths never shifts icons.
    let icon_x = (WIDTH - 64.0).round();
    let main_center = vec2(icon_x, y + 11.0);
    let off_tint = color_u8!(168, 186, 198, 225);

    // Upper smaller silhouettes: every occupied inactive combat slot stacked vertically at equal size.
    for (idx, entry) in off_entries.iter().enumerate() {
        let off_center = vec2(icon_x, y - 1.0 - idx as f32 * 10.0);
        match entry.item {
            SlotItem::Weapon(kind) => {
                weapons.draw_hud(
                    kind,
                    entry.attachments,
                    off_center,
                    off_bounds,
                    0.78,
                    INK,
                    off_tint,
                );
            }
            SlotItem::Throwable(gkind) => {
                draw_throwable_silhouette_outlined(gkind, off_center, 1.0, INK, off_tint);
                let qty = entry.count.to_string();
                outlined_label(
                    &qty,
                    off_center.x + 8.0,
                    off_center.y + 1.0,
                    0.9,
                    IVORY,
                );
            }
        }
    }

    // Bottom larger silhouette: currently held active weapon or throwable.
    let Some(entry) = main_entry else {
        return;
    };
    match entry.item {
        SlotItem::Weapon(kind) => {
            weapons.draw_hud(
                kind,
                entry.attachments,
                main_center,
                main_bounds,
                1.0,
                INK,
                IVORY,
            );

            if let Some((rounds, reserve, _mode, reload, big_txt, sub_txt, big_x, sub_x)) =
                firearm_layout
            {
                let big_col = if rounds == 0 { GOLD } else { IVORY };
                let sub_col = match reserve {
                    Some(0) => SEMANTIC_DANGER,
                    Some(_) => with_alpha(TEXT_PRIMARY, 0.90),
                    None => ACCENT_GOLD,
                };
                outlined_label(&big_txt, big_x, big_y, big_scale, big_col);
                outlined_label(&sub_txt, sub_x, sub_y, sub_scale, sub_col);

                if let Some(prog) = reload {
                    rect(big_x, big_y + 16.0, (right_edge - big_x) * prog, 1.0, GOLD);
                }
            } else if let Some(prog) = match kind {
                WeaponKind::Spear => player.spear.charge_fraction(),
                WeaponKind::Dagger => player.dagger_throw.charge_fraction(),
                _ => None,
            } {
                rect(
                    main_center.x - 16.0,
                    main_center.y + 9.0,
                    32.0 * prog,
                    1.0,
                    GOLD,
                );
            }
        }
        SlotItem::Throwable(gkind) => {
            draw_throwable_silhouette_outlined(gkind, main_center, 1.5, INK, IVORY);

            // Throwable in main hand shows remaining count in the big ammo spot and hides mode_icon.
            if let Some((txt, big_x)) = throwable_layout {
                let col = if player.grenade_hand.aiming || player.grenade_hand.pin_pulled {
                    GOLD
                } else {
                    IVORY
                };
                outlined_label(&txt, big_x, big_y, big_scale, col);
            }
        }
    }
    if player.is_switching() {
        let bar_w = main_bounds.x;
        let bar_x = (main_center.x - bar_w * 0.5).round();
        rect(bar_x, main_center.y + 9.0, bar_w, 1.0, color_u8!(17, 23, 33, 210));
        rect(bar_x, main_center.y + 9.0, bar_w * player.switch_progress(), 1.0, GOLD);
    }
}

fn shadow(pos: Vec2, radius: f32) {
    let color = color_u8!(5, 12, 18, 145);
    rect(
        pos.x - radius + 2.0,
        pos.y - 3.0,
        radius * 2.0 - 4.0,
        6.0,
        color,
    );
    rect(pos.x - radius, pos.y - 1.0, 2.0, 3.0, color);
    rect(pos.x + radius - 2.0, pos.y - 1.0, 2.0, 3.0, color);
}

fn diamond(x: f32, y: f32, radius: i32, color: Color) {
    for row in -radius..=radius {
        let half = (radius - row.abs()) as f32;
        rect(x - half, y + row as f32, half * 2.0 + 1.0, 1.0, color);
    }
}

fn rect(x: f32, y: f32, width: f32, height: f32, color: Color) {
    draw_rectangle(x.round(), y.round(), width.round(), height.round(), color);
}

#[cfg(test)]
mod tests {
    use super::slot_display_name;
    use crate::armor::ArmorLevel;
    use crate::editor::board::MAX_SLOTS;
    use crate::editor::combat::{Role, Slot};
    use crate::localization::Language;
    use crate::weapon::WeaponKind;
    use macroquad::prelude::ivec2;

    #[test]
    fn slot_display_name_uses_author_names_and_disambiguates_duplicates() {
        let mut slots = [Slot::empty(ivec2(1, 1)); MAX_SLOTS];
        slots[0] = Slot {
            role: Role::Author("antigravity-gemini-4-hydrogen"),
            weapon: WeaponKind::Carbine,
            tile: ivec2(1, 1),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Author("baseline"),
            weapon: WeaponKind::Carbine,
            tile: ivec2(2, 1),
            armor: ArmorLevel::None,
        };
        slots[2] = Slot {
            role: Role::Author("baseline"),
            weapon: WeaponKind::Rifle,
            tile: ivec2(3, 1),
            armor: ArmorLevel::None,
        };
        assert_eq!(
            slot_display_name(&slots, 0, Language::SimplifiedChinese),
            "antigravity-gemini-4-hydrogen"
        );
        assert_eq!(
            slot_display_name(&slots, 1, Language::SimplifiedChinese),
            "baseline#1"
        );
        assert_eq!(
            slot_display_name(&slots, 2, Language::SimplifiedChinese),
            "baseline#2"
        );
    }
}

// Keep world projection and the screen-space HUD in one pass for every session.
#[allow(clippy::too_many_arguments)]
pub fn draw_match(
    camera: &mut Camera2D,
    base_zoom: Vec2,
    canvas_center: Vec2,
    hero: &HeroArt,
    gear: &GearSprites,
    fog_renderer: &mut FogRenderer,
    game: &Game,
    weapons: &WeaponSprites,
    paused: bool,
    pointer_ui: (Option<Vec2>, Vec2),
    world_view: MapView,
    language: Language,
    hud_binds: (bool, &KeyBindings),
    ping_wheel: &PingWheelUi,
    spectator_ui: (bool, f32),
    minimap_cache: &mut MinimapCache,
    result_ui: ResultScreenState,
) {
    if let Some(b)=game.battle.as_ref()
        && let Some(r)=b.flight()
        && let Some(i)=b.inventory_owner().filter(|&i|b.airborne(i))
            .or_else(|| if !spectator_ui.0 && !game.has_live_player() {b.observed().map(|(i,_)|i)}else{None})
        && let Some(a)=r.rider(i) {
        camera.zoom=base_zoom;
        camera.target=canvas_center;
        camera.rotation=0.;
        set_camera(camera);
        fog_renderer.touchdown = if b.inventory_owner() == Some(i) && a.altitude < 8. {
            b.board.survey().and_then(|survey| {
                let texture = minimap_cache.overhead.as_ref()?.chart(survey)?;
                let approach = touchdown::Approach {
                    survey,
                    seed: b.survival.as_ref()?.seed,
                    slot: i,
                    pos: a.pos(),
                    time: game.time,
                };
                Some((approach, texture))
            })
        } else {
            None
        };
        airlift::show(game,b,i,a,minimap_cache,language,hud_binds.1,hud_binds.0,camera,base_zoom,canvas_center);
        return;
    }
    camera.zoom = base_zoom * world_view.zoom;
    camera.target = canvas_center + world_view.offset;
    camera.rotation = world_view.rotation;
    set_camera(camera);
    draw_world(
        game,
        hero,
        weapons,
        gear,
        world_view.visible(),
        language,
        fog_renderer,
        spectator_ui.0,
    );

    camera.zoom = base_zoom;
    camera.target = canvas_center;
    camera.rotation = 0.;
    set_camera(camera);
    draw_ui(
        game,
        weapons,
        paused,
        pointer_ui,
        world_view,
        language,
        hud_binds,
        ping_wheel,
        spectator_ui,
        minimap_cache,
        result_ui,
    );
}

#[test]
fn training_and_match_durability() {
    for level in ArmorLevel::ALL_VESTS {
        let mut a = ArmorState::from_level(level);
        assert_eq!(armor_width(a, 16.), Some(16.));
        a.durability_units /= 2;
        assert_eq!(armor_width(a, 16.), Some(8.));
        assert_eq!(armor_width(a, 102.), Some(51.));
        a.durability_units = 0;
        assert_eq!(armor_width(a, 16.), None);
    }
    assert_eq!(armor_width(ArmorState::NONE, 102.), None);
}
