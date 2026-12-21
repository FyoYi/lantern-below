use crate::{
    armor::ArmorLevel,
    balance::combat_balance,
    gun_settings::{FireMode, Tuning},
    localization::Language,
    menu::widgets::{
        AQUA, BORDER_DIM, BORDER_GOLD, CARD_BOT, CARD_TOP, CORAL, GOLD, HAIRLINE, HERO_BOT,
        HERO_TOP, IVORY, PANEL_BOT, PANEL_TOP, SPECULAR, WELL_BG, draw_accent_divider,
        draw_corner_ticks, draw_hairline_rect, draw_hgrad_rect, draw_radial_glow, draw_soft_shadow,
        draw_vgrad_rect, lerp_color, platform_accent, with_alpha,
    },
    pixel_text::{label, label_shadow, width},
    title::{button, edit_seed_text},
    weapon::WeaponKind,
    weapon_art::WeaponSprites,
    weapon_settings::{Module, WeaponProfiles},
};
use super::board::{Board, CellKind, MAX_SLOTS, center, tier_label, tier_side};
use super::combat::{
    Level, MatchConfig, MatchMode, MatchRules, PlayMode, Role, Slot, TeamPreset,
};
use macroquad::prelude::*;

const ARENA: Rect = Rect::new(9., 25., 224., 224.);
const INK: Color = color_u8!(13, 22, 29, 255);
const TEXT: Color = color_u8!(234, 230, 210, 255);
const MUTED: Color = color_u8!(150, 174, 174, 255);
pub(crate) const ACCENTS: [Color; MAX_SLOTS] = [
    color_u8!(94, 219, 199, 255),
    color_u8!(251, 153, 108, 255),
    color_u8!(158, 180, 254, 255),
    color_u8!(221, 164, 232, 255),
    color_u8!(247, 206, 114, 255),
    color_u8!(132, 214, 128, 255),
    color_u8!(245, 134, 165, 255),
    color_u8!(128, 204, 240, 255),
    color_u8!(255, 178, 128, 255),
    color_u8!(168, 232, 164, 255),
    color_u8!(188, 164, 255, 255),
    color_u8!(255, 224, 148, 255),
    color_u8!(114, 228, 216, 255),
    color_u8!(246, 148, 186, 255),
    color_u8!(164, 204, 250, 255),
    color_u8!(218, 226, 132, 255),
    color_u8!(255, 164, 156, 255),
    color_u8!(146, 236, 206, 255),
    color_u8!(206, 186, 252, 255),
    color_u8!(248, 200, 142, 255),
    color_u8!(136, 214, 238, 255),
    color_u8!(234, 152, 204, 255),
    color_u8!(182, 228, 142, 255),
    color_u8!(252, 182, 142, 255),
    color_u8!(162, 198, 246, 255),
    color_u8!(244, 214, 138, 255),
    color_u8!(138, 230, 186, 255),
    color_u8!(236, 168, 236, 255),
    color_u8!(252, 148, 156, 255),
    color_u8!(154, 220, 236, 255),
    color_u8!(212, 232, 156, 255),
    color_u8!(246, 174, 212, 255), GOLD,GOLD,GOLD,GOLD,
];
pub(crate) const IDS: [&str; MAX_SLOTS] = [
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
    "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "31", "32","33","34","35","36",
];

pub(crate) fn team_color(team: u8) -> Color {
    match team {
        0 => color_u8!(102, 224, 210, 255),
        1 => color_u8!(245, 114, 118, 255),
        2 => color_u8!(245, 200, 96, 255),
        3 => color_u8!(144, 228, 128, 255),
        other => ACCENTS[(other as usize) % MAX_SLOTS],
    }
}

const SAVE: Rect = Rect::new(69., 3., 79., 18.);
const LOAD: Rect = Rect::new(152., 3., 81., 18.);
const MODE_PICK: Rect = Rect::new(388., 48., 83., 17.);
const MAP_PICK: Rect = Rect::new(239., 3., 107., 18.);
const SEED_BUTTON: Rect = Rect::new(349., 3., 121., 18.);
const SEED_CANCEL: Rect = Rect::new(133., 154., 83., 23.);
const SEED_APPLY: Rect = Rect::new(230., 154., 117., 23.);

const TAB_FIGHTERS: Rect = Rect::new(246., 25., 72., 19.);
const TAB_MAP: Rect = Rect::new(322., 25., 72., 19.);
const TAB_RULES: Rect = Rect::new(398., 25., 72., 19.);

fn preset_pill(idx: usize) -> Rect {
    Rect::new(246. + idx as f32 * 57., 70., 53., 19.)
}

const KILLS_DEC: Rect = Rect::new(360., 102., 22., 19.);
const KILLS_BOX: Rect = Rect::new(384., 102., 62., 19.);
const KILLS_INC: Rect = Rect::new(448., 102., 22., 19.);

const INT_DEC: Rect = Rect::new(306., 130., 18., 19.);
const INT_BOX: Rect = Rect::new(325., 130., 38., 19.);
const INT_INC: Rect = Rect::new(364., 130., 18., 19.);
const CNT_DEC: Rect = Rect::new(396., 130., 18., 19.);
const CNT_BOX: Rect = Rect::new(415., 130., 36., 19.);
const CNT_INC: Rect = Rect::new(452., 130., 18., 19.);

fn zone_cnt_pill(idx: usize) -> Rect {
    Rect::new(384. + idx as f32 * 30., 119., 26., 19.)
}

const BOT_PAGE_PREV: Rect = Rect::new(326., 104., 18., 13.);
const BOT_PAGE_NEXT: Rect = Rect::new(346., 104., 18., 13.);
const BOT_APPLY_TEAM: Rect = Rect::new(376., 104., 94., 13.);

fn bot_grid_rect(vis_idx: usize) -> Rect {
    let col = (vis_idx % 2) as f32;
    let row = (vis_idx / 2) as f32;
    Rect::new(246. + col * 114., 120. + row * 19.0, 110., 17.0)
}

const TEAM_DEC: Rect = Rect::new(300., 200., 26., 18.);
const TEAM_BOX: Rect = Rect::new(328., 200., 114., 18.);
const TEAM_INC: Rect = Rect::new(444., 200., 26., 18.);

const PRESET_MODAL_RECT: Rect = Rect::new(36., 20., 408., 230.);
const PRESET_MODAL_CLOSE: Rect = Rect::new(388., 25., 48., 16.);

fn preset_row_rect(slot: usize) -> Rect {
    Rect::new(46., 49. + slot as f32 * 28.0, 388., 25.0)
}

const SPAWN_DEC: Rect = Rect::new(246., 49., 20., 21.);
const SPAWN_COUNT_BOX: Rect = Rect::new(268., 49., 36., 21.);
const SPAWN_INC: Rect = Rect::new(306., 49., 20., 21.);
const RANDOM_LEVEL: Rect = Rect::new(331., 49., 73., 21.);
const BLANK_LEVEL: Rect = Rect::new(408., 49., 62., 21.);
const SEAL_BOUNDS: Rect = Rect::new(246., 184., 106., 21.);
const UNDO: Rect = Rect::new(357., 184., 54., 21.);
const REDO: Rect = Rect::new(416., 184., 54., 21.);

const MENU: Rect = Rect::new(246., 234., 48., 23.);
const BACK: Rect = Rect::new(298., 234., 56., 23.);
const PLAY: Rect = Rect::new(358., 234., 112., 23.);

fn column(i: usize, y: f32) -> Rect {
    Rect::new(246. + i as f32 * 76., y, 72., 19.)
}

fn slot_pill(i: usize) -> Rect {
    Rect::new(
        246. + (i % 16) as f32 * 14.,
        46. + (i / 16) as f32 * 12.,
        13.,
        11.,
    )
}

fn palette_rect(i: usize) -> Rect {
    let col = (i % 2) as f32;
    let row = (i / 2) as f32;
    Rect::new(246. + col * 114., 88. + row * 23., 110., 20.)
}

fn screen(board: &Board, world: Vec2) -> Vec2 {
    ARENA.point() + world * (ARENA.w / board.size())
}

fn level_name(level: Level, lang: Language) -> &'static str {
    match level {
        Level::Easy => lang.text("Easy", "简单"),
        Level::Medium => lang.text("Medium", "中等"),
        Level::Hard => lang.text("Hard", "困难"),
    }
}

pub(crate) fn role_name(role: Role, lang: Language) -> &'static str {
    match role {
        Role::Empty => lang.text("Empty", "空位"),
        Role::Human => lang.text("Player", "玩家"),
        Role::Bot(l) => level_name(l, lang),
        Role::Author(name) => name,
    }
}

fn fitted(text: &str, x: f32, y: f32, max: f32, color: Color) {
    label_shadow(text, x, y, (max / width(text, 1.).max(1.)).min(1.), color);
}

fn fitted_button(r: Rect, text: &str, p: Vec2, primary: bool, enabled: bool) {
    let hover = enabled && r.contains(p);
    if !enabled {
        draw_rectangle(r.x, r.y, r.w, r.h, color_u8!(14, 19, 28, 195));
        draw_hairline_rect(r, color_u8!(120, 140, 165, 28));
    } else if primary {
        draw_radial_glow(
            r.center(),
            r.w * 0.40,
            Color::new(1.0, 0.74, 0.30, if hover { 0.22 } else { 0.11 }),
            16,
        );
        draw_soft_shadow(r, 1.8, 0.28);
        let top = if hover { color_u8!(255, 232, 168, 255) } else { HERO_TOP };
        let bot = if hover { color_u8!(234, 162, 74, 255) } else { HERO_BOT };
        draw_vgrad_rect(r, top, bot);
        draw_hairline_rect(r, if hover { IVORY } else { with_alpha(BORDER_GOLD, 0.90) });
        draw_rectangle(
            r.x + 1.0,
            r.y + 0.6,
            (r.w - 2.0).max(0.0),
            0.7,
            color_u8!(255, 246, 214, 150),
        );
    } else {
        let top = if hover { color_u8!(44, 62, 88, 252) } else { CARD_TOP };
        let bot = if hover { color_u8!(28, 41, 60, 252) } else { CARD_BOT };
        draw_vgrad_rect(r, top, bot);
        draw_hairline_rect(r, if hover { with_alpha(BORDER_GOLD, 0.85) } else { HAIRLINE });
        draw_rectangle(
            r.x + 1.0,
            r.y + 0.6,
            (r.w - 2.0).max(0.0),
            0.7,
            SPECULAR,
        );
    }
    let max_w = (r.w - 6.).max(4.);
    let scale = (max_w / width(text, 1.).max(1.)).min(1.);
    let tw = width(text, scale);
    let tx = (r.x + ((r.w - tw) * 0.5).max(3.)).round();
    let ty = (r.center().y - crate::pixel_text::height(text, scale) * 0.5).round();
    if primary && enabled {
        label(text, tx, ty, scale, INK);
    } else if enabled {
        label_shadow(text, tx, ty, scale, if hover { GOLD } else { TEXT });
    } else {
        label(text, tx, ty, scale, color_u8!(102, 118, 134, 210));
    }
}

fn accent_button(r: Rect, text: &str, p: Vec2, accent: Color, active: bool, enabled: bool) {
    let hover = enabled && r.contains(p);
    if !enabled {
        draw_rectangle(r.x, r.y, r.w, r.h, color_u8!(14, 19, 28, 195));
        draw_hairline_rect(r, color_u8!(120, 140, 165, 28));
    } else {
        let tint_top = lerp_color(CARD_TOP, accent, if active { 0.28 } else if hover { 0.18 } else { 0.10 });
        let tint_bot = lerp_color(CARD_BOT, accent, if active { 0.22 } else if hover { 0.14 } else { 0.06 });
        draw_vgrad_rect(r, tint_top, tint_bot);
        draw_hairline_rect(
            r,
            if active {
                accent
            } else if hover {
                with_alpha(accent, 0.85)
            } else {
                with_alpha(accent, 0.45)
            },
        );
        draw_rectangle(
            r.x + 1.0,
            r.y + 3.0,
            2.0,
            (r.h - 6.0).max(2.0),
            accent,
        );
    }
    let max_w = (r.w - 10.).max(4.);
    let scale = (max_w / width(text, 1.).max(1.)).min(1.);
    let tw = width(text, scale);
    let tx = (r.x + ((r.w - tw) * 0.5).max(5.)).round();
    let ty = (r.center().y - crate::pixel_text::height(text, scale) * 0.5).round();
    if enabled {
        label_shadow(text, tx, ty, scale, if active || hover { IVORY } else { TEXT });
    } else {
        label(text, tx, ty, scale, color_u8!(102, 118, 134, 210));
    }
}

fn bot_author_card(r: Rect, short_name: &str, p: Vec2, pcol: Color, selected: bool, enabled: bool) {
    let hover = enabled && r.contains(p);
    if !enabled {
        draw_rectangle(r.x, r.y, r.w, r.h, color_u8!(13, 19, 28, 185));
        draw_hairline_rect(r, color_u8!(120, 140, 165, 24));
        draw_rectangle(r.x + 1.0, r.y + 2.5, 2.0, r.h - 5.0, with_alpha(pcol, 0.24));
    } else {
        let top = lerp_color(CARD_TOP, pcol, if selected { 0.24 } else if hover { 0.14 } else { 0.03 });
        let bot = lerp_color(CARD_BOT, pcol, if selected { 0.16 } else if hover { 0.08 } else { 0.01 });
        draw_vgrad_rect(r, top, bot);
        draw_hairline_rect(
            r,
            if selected {
                pcol
            } else if hover {
                with_alpha(pcol, 0.78)
            } else {
                HAIRLINE
            },
        );
        draw_rectangle(r.x + 1.0, r.y + 0.6, (r.w - 2.0).max(0.0), 0.7, SPECULAR);
        draw_rectangle(r.x + 1.0, r.y + 2.5, 2.5, r.h - 5.0, pcol);
    }
    let max_w = (r.w - 11.0).max(4.0);
    let scale = (max_w / width(short_name, 1.0).max(1.0)).min(0.86);
    let tx = r.x + 6.5;
    let ty = (r.center().y - crate::pixel_text::height(short_name, scale) * 0.5).round();
    if enabled {
        label_shadow(
            short_name,
            tx,
            ty,
            scale,
            if selected || hover { IVORY } else { TEXT },
        );
    } else {
        label(short_name, tx, ty, scale, color_u8!(98, 114, 130, 195));
    }
}

fn draw_brush_swatch(tool: Placeable, x: f32, y: f32) {
    let base = tool.swatch();
    draw_rectangle(x, y, 8.0, 8.0, base);
    match tool {
        Placeable::Boundary => {
            draw_hairline_rect(Rect::new(x, y, 8.0, 8.0), IVORY);
            draw_rectangle(x + 2.0, y + 2.0, 4.0, 4.0, color_u8!(48, 60, 72, 255));
        }
        Placeable::Spawn => {
            draw_rectangle(x, y, 8.0, 8.0, WELL_BG);
            draw_circle_lines(x + 4.0, y + 4.0, 2.8, 0.9, AQUA);
            draw_circle(x + 4.0, y + 4.0, 1.1, GOLD);
        }
        Placeable::StoneHigh | Placeable::WoodHigh => {
            draw_rectangle(x, y, 8.0, 2.0, with_alpha(WHITE, 0.28));
            draw_rectangle(x, y + 6.0, 8.0, 2.0, with_alpha(INK, 0.45));
        }
        Placeable::StoneLow => {
            draw_rectangle(x + 1.0, y + 1.0, 6.0, 2.0, with_alpha(WHITE, 0.20));
        }
        Placeable::WoodLow => {
            draw_line(x + 1.0, y + 1.0, x + 7.0, y + 7.0, 0.9, color_u8!(108, 68, 36, 220));
            draw_line(x + 1.0, y + 4.0, x + 7.0, y + 4.0, 0.7, color_u8!(214, 166, 112, 160));
        }
        Placeable::Floor => {
            draw_rectangle(x, y, 4.0, 4.0, color_u8!(42, 63, 66, 255));
            draw_rectangle(x + 4.0, y + 4.0, 4.0, 4.0, color_u8!(42, 63, 66, 255));
        }
        Placeable::Void => {
            draw_line(x + 1.5, y + 1.5, x + 6.5, y + 6.5, 0.7, color_u8!(65, 82, 98, 160));
        }
    }
    draw_hairline_rect(Rect::new(x, y, 8.0, 8.0), color_u8!(7, 10, 17, 200));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditorTab {
    Fighters,
    Map,
    Rules,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Placeable {
    Boundary,
    Spawn,
    StoneHigh,
    StoneLow,
    WoodHigh,
    WoodLow,
    Floor,
    Void,
}

impl Placeable {
    pub const ALL: [Self; 8] = [
        Self::Boundary,
        Self::Spawn,
        Self::StoneHigh,
        Self::StoneLow,
        Self::WoodHigh,
        Self::WoodLow,
        Self::Floor,
        Self::Void,
    ];

    pub const TERRAIN: [Self; 7] = [
        Self::Boundary,
        Self::StoneHigh,
        Self::StoneLow,
        Self::WoodHigh,
        Self::WoodLow,
        Self::Floor,
        Self::Void,
    ];

    fn cell_kind(self) -> Option<CellKind> {
        Some(match self {
            Self::Boundary => CellKind::Boundary,
            Self::StoneHigh => CellKind::StoneHigh,
            Self::StoneLow => CellKind::StoneLow,
            Self::WoodHigh => CellKind::WoodHigh,
            Self::WoodLow => CellKind::WoodLow,
            Self::Floor => CellKind::Floor,
            Self::Void => CellKind::Void,
            Self::Spawn => return None,
        })
    }

    fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Boundary => lang.text("Boundary", "边界墙"),
            Self::Spawn => lang.text("Spawn", "出生点"),
            Self::StoneHigh => lang.text("Tall Stone", "高石墙"),
            Self::StoneLow => lang.text("Low Stone", "低石掩"),
            Self::WoodHigh => lang.text("Tall Wood", "高木墙"),
            Self::WoodLow => lang.text("Wood Crate", "低木箱"),
            Self::Floor => lang.text("Floor", "地板"),
            Self::Void => lang.text("Void", "界外空"),
        }
    }

    fn swatch(self) -> Color {
        match self {
            Self::Boundary => color_u8!(102, 118, 128, 255),
            Self::Spawn => ACCENTS[0],
            Self::StoneHigh => color_u8!(79, 92, 94, 255),
            Self::StoneLow => color_u8!(110, 126, 128, 255),
            Self::WoodHigh => color_u8!(128, 86, 52, 255),
            Self::WoodLow => color_u8!(168, 118, 68, 255),
            Self::Floor => color_u8!(34, 53, 55, 255),
            Self::Void => color_u8!(9, 13, 19, 255),
        }
    }
}

pub use super::Setup;

pub enum Action {
    Edit,
    Menu,
    Training,
    Start(Setup),
}

type Snapshot = (Board, [Slot; MAX_SLOTS]);

#[derive(Default)]
pub(super) struct Brush {
    stroke: Option<(IVec2, CellKind, Snapshot)>,
    undo: std::collections::VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
}

impl Brush {
    fn push_undo(&mut self, state: Snapshot) {
        if self.undo.len() >= 32 {
            self.undo.pop_front();
        }
        self.undo.push_back(state);
        self.redo.clear();
    }

    pub(super) fn finish(&mut self, board: Board, slots: [Slot; MAX_SLOTS]) {
        if let Some((_, _, original)) = self.stroke.take()
            && (original.0 != board || original.1 != slots)
        {
            self.push_undo(original);
        }
    }

    fn paint_segment(
        board: &mut Board,
        slots: [Slot; MAX_SLOTS],
        from: IVec2,
        to: IVec2,
        kind: CellKind,
    ) -> bool {
        let active: Vec<IVec2> = slots
            .iter()
            .filter(|s| s.role != Role::Empty)
            .map(|s| s.tile)
            .collect();
        let steps = (to - from).abs().max_element().max(1);
        let mut allowed = true;
        for n in 0..=steps {
            let cell = from
                .as_vec2()
                .lerp(to.as_vec2(), n as f32 / steps as f32)
                .round()
                .as_ivec2();
            allowed &= board.paint_kind(cell, kind, &active);
        }
        allowed
    }

    pub(super) fn paint(
        &mut self,
        board: &mut Board,
        slots: [Slot; MAX_SLOTS],
        tile: IVec2,
        kind: CellKind,
    ) -> bool {
        if self.stroke.is_some_and(|(_, mode, _)| mode != kind) {
            self.finish(*board, slots);
        }
        let (last, _, _) = self.stroke.get_or_insert((tile, kind, (*board, slots)));
        let from = *last;
        *last = tile;
        Self::paint_segment(board, slots, from, tile, kind)
    }

    pub(super) fn undo(&mut self, board: &mut Board, slots: &mut [Slot; MAX_SLOTS]) {
        self.finish(*board, *slots);
        if let Some((prev_board, prev_slots)) = self.undo.pop_back() {
            let curr = (
                std::mem::replace(board, prev_board),
                std::mem::replace(slots, prev_slots),
            );
            self.redo.push(curr);
        }
    }

    pub(super) fn redo(&mut self, board: &mut Board, slots: &mut [Slot; MAX_SLOTS]) {
        self.finish(*board, *slots);
        if let Some((next_board, next_slots)) = self.redo.pop() {
            let curr = (
                std::mem::replace(board, next_board),
                std::mem::replace(slots, next_slots),
            );
            self.undo.push_back(curr);
        }
    }
}

pub struct Editor {
    online: bool,
    seed: u64,
    seed_edit: Option<(String, bool)>,
    board: Board,
    tab: EditorTab,
    tool: Placeable,
    spawn_count: usize,
    last_line_tile: Option<IVec2>,
    brush: Brush,
    slots: [Slot; MAX_SLOTS],
    selected: usize,
    fog_of_war: bool,
    config: MatchConfig,
    rules: MatchRules,
    preset_slot: usize,
    preset_modal: bool,
    bot_author_page: usize,
    notice: Option<(&'static str, &'static str, f64)>,
    board_tex: Option<Texture2D>,
    board_dirty: bool,
    preview_spawns: Vec<IVec2>,
    preview_key: (u64, usize, PlayMode),
}

fn default_author_role() -> Role {
    crate::bots::default_bot_package().map_or(Role::Bot(Level::Hard), Role::Author)
}

fn default_slots_for_spawns(spawns: &[IVec2]) -> [Slot; MAX_SLOTS] {
    let authors = crate::bots::list_packages();
    let bot_levels = [Level::Easy, Level::Medium, Level::Hard];
    std::array::from_fn(|i| {
        if let Some(&tile) = spawns.get(i) {
            let role = if i == 0 {
                Role::Human
            } else if !authors.is_empty() {
                Role::Author(authors[(i - 1) % authors.len()])
            } else {
                Role::Bot(bot_levels[(i - 1) % bot_levels.len()])
            };
            Slot {
                role,
                weapon: WeaponKind::Carbine,
                tile,
                armor: ArmorLevel::None,
            }
        } else {
            Slot::empty(spawns.first().copied().unwrap_or(ivec2(1, 1)))
        }
    })
}

impl Editor {
    fn active_player_count(&self) -> usize {
        self.slots
            .iter()
            .filter(|s| s.role != Role::Empty)
            .count()
            .max(2)
    }

    fn ensure_board_cache(&mut self) {
        let dirty_board = self.board_dirty || self.board_tex.is_none();
        if dirty_board {
            let side = self.board.side().max(1);
            let mut img = Image::gen_image_color(
                side as u16,
                side as u16,
                color_u8!(34, 53, 55, 255),
            );
            for y in 0..side {
                for x in 0..side {
                    let c = match self.board.cell_kind(ivec2(x as i32, y as i32)) {
                        CellKind::Floor => {
                            if (x + y).is_multiple_of(2) {
                                color_u8!(30, 48, 50, 255)
                            } else {
                                color_u8!(34, 53, 55, 255)
                            }
                        }
                        CellKind::Void => color_u8!(9, 13, 19, 255),
                        CellKind::Boundary => color_u8!(98, 114, 124, 255),
                        CellKind::StoneHigh => color_u8!(79, 92, 94, 255),
                        CellKind::StoneLow => color_u8!(108, 124, 126, 255),
                        CellKind::WoodHigh => color_u8!(122, 82, 50, 255),
                        CellKind::WoodLow => color_u8!(168, 118, 68, 255),
                    };
                    img.set_pixel(x as u32, y as u32, if matches!(side,193|255|384){crate::view::valley::swatch(side,x as i32,y as i32)}else{c});
                }
            }
            let tex = Texture2D::from_image(&img);
            tex.set_filter(FilterMode::Nearest);
            self.board_tex = Some(tex);
            self.board_dirty = false;
        }
        let key = (self.seed, self.active_player_count(), self.rules.play_mode);
        if dirty_board || self.preview_key != key {
            self.preview_spawns = if self.rules.play_mode == PlayMode::Legacy {
                Vec::new()
            } else {
                super::combat::preview_random_spawn_points(&self.board, key.1, self.seed)
            };
            self.preview_key = key;
        }
    }

    pub fn setup(&self) -> Setup {
        let mut rules = self.rules;
        rules.spawn_point_count =
            super::combat::tactical_spawn_count(self.active_player_count()).min(u8::MAX as usize) as u8;
        Setup {
            seed: self.seed,
            board: self.board,
            slots: self.slots,
            fog_of_war: self.fog_of_war,
            config: self.config,
            rules,
        }
    }

    pub fn load_setup(&mut self, setup: Setup) {
        self.brush.push_undo((self.board, self.slots));
        self.seed = setup.seed;
        self.board = setup.board;
        self.slots = setup.slots;
        self.fog_of_war = !self.online || setup.fog_of_war;
        self.config = setup.config;
        self.rules = if setup.rules.play_mode != PlayMode::TeamDeathmatch
            && !((self.online || super::ruins::Ruin::identify(&setup.board).is_some()) && setup.rules.play_mode == PlayMode::ControlPoint)
        {
            let mut r = MatchRules::default();
            r.team_preset = setup.rules.team_preset;
            r.teams = setup.rules.teams;
            r.spawn_point_count = setup.rules.spawn_point_count.clamp(4, 16);
            r.apply_preset(&self.slots);
            r
        } else {
            setup.rules
        };
        if super::ruins::Ruin::identify(&self.board).is_some() {
            self.rules.apply_for_board(&self.board, &self.slots);
        }
        self.spawn_count = self
            .slots
            .iter()
            .filter(|s| s.role != Role::Empty)
            .count()
            .clamp(2, MAX_SLOTS);
        self.seed_edit = None;
        self.last_line_tile = None;
        self.board_dirty = true;
    }

    pub(crate) fn new_online() -> Self {
        Self { online: true, ..Self::new() }
    }

    pub fn new() -> Self {
        let seed = u64::from(rand::gen_range(0u32, u32::MAX));
        let spawn_count = 4;
        let (board, spawns) = Board::generate_level(seed, spawn_count);
        let slots = default_slots_for_spawns(&spawns);
        let config = MatchConfig {
            mode: MatchMode::LoadoutDeathmatch,
            target_kills: 30,
            crate_interval: 22,
            crate_count: 2,
            crate_pool: super::combat::default_crate_pool(),
        };
        let mut rules = MatchRules::default();
        rules.apply_preset(&slots);
        let preview_spawns = super::combat::preview_random_spawn_points(&board, spawn_count, seed);
        Self {
            online: false,
            seed,
            board,
            seed_edit: None,
            tab: EditorTab::Fighters,
            tool: Placeable::Boundary,
            spawn_count,
            last_line_tile: None,
            brush: Brush::default(),
            slots,
            selected: 0,
            fog_of_war: true,
            config,
            rules,
            preset_slot: 0,
            preset_modal: false,
            bot_author_page: 0,
            notice: None,
            board_tex: None,
            board_dirty: true,
            preview_spawns,
            preview_key: (seed, spawn_count, rules.play_mode),
        }
    }

    fn active_spawns(&self) -> Vec<IVec2> {
        self.slots
            .iter()
            .filter(|s| s.role != Role::Empty)
            .map(|s| s.tile)
            .collect()
    }

    fn randomize_level(&mut self, seed: u64, preserve_loadout: bool) {
        self.replace_level(None, seed, preserve_loadout);
    }

    fn replace_level(&mut self, ruin: Option<super::ruins::Ruin>, seed: u64, preserve_loadout: bool) {
        self.brush.push_undo((self.board, self.slots));
        self.seed = seed;
        if ruin.is_none() && !self.online && self.rules.play_mode == PlayMode::ControlPoint {
            self.rules.play_mode = PlayMode::TeamDeathmatch;
            self.rules.team_preset = TeamPreset::Solo;
        }
        let (board, spawns) = ruin.map_or_else(|| Board::generate_level(seed, self.spawn_count),
            |r| (r.board(), r.points(self.spawn_count)));
        self.board = board;
        let old = self.slots;
        let mut next = default_slots_for_spawns(&spawns);
        if preserve_loadout && old.iter().filter(|s| s.role != Role::Empty).count() == spawns.len() {
            next = old;
            for slot in next.iter_mut().filter(|s| s.role == Role::Empty) {
                slot.tile = spawns[0];
            }
            for (slot, tile) in next.iter_mut().filter(|s| s.role != Role::Empty).zip(spawns) {
                slot.tile = tile;
            }
        } else if preserve_loadout {
            for (i, slot) in next.iter_mut().enumerate() {
                if slot.role != Role::Empty && old[i].role != Role::Empty {
                    slot.role = old[i].role;
                    slot.weapon = old[i].weapon;
                    slot.armor = old[i].armor;
                }
            }
            if !next.iter().any(|s| s.role == Role::Human) {
                next[0].role = Role::Human;
            }
        }
        self.slots = next;
        self.rules.apply_for_board(&self.board, &self.slots);
        self.last_line_tile = None;
        self.selected = self
            .slots
            .iter()
            .position(|s| s.role == Role::Human)
            .unwrap_or(0);
        self.notice = None;
        self.board_dirty = true;
    }

    fn set_blank(&mut self) {
        self.brush.push_undo((self.board, self.slots));
        let side = tier_side(self.spawn_count);
        self.board = Board::blank_with_side(side);
        let s = side as i32;
        let count = self.spawn_count.clamp(2, MAX_SLOTS);
        let cols = (count as f32).sqrt().ceil() as i32;
        let rows = (count as i32 + cols - 1) / cols;
        let mut spawns = Vec::with_capacity(count);
        for r in 0..rows {
            for c in 0..cols {
                if spawns.len() >= count {
                    break;
                }
                let x = 2 + ((c * (s - 5)) / (cols - 1).max(1));
                let y = 2 + ((r * (s - 5)) / (rows - 1).max(1));
                spawns.push(ivec2(x, y));
            }
        }
        self.slots = default_slots_for_spawns(&spawns);
        self.rules.apply_for_board(&self.board, &self.slots);
        self.selected = 0;
        self.last_line_tile = None;
        self.board_dirty = true;
        self.notice = Some((
            "BLANK CANVAS READY - FRAME WALLS",
            "已清空画布，可自行绘制边界墙与障碍",
            get_time() + 2.5,
        ));
    }

    fn sync_tier_if_crossed(&mut self) {
        let active = self
            .slots
            .iter()
            .filter(|s| s.role != Role::Empty)
            .count()
            .clamp(2, MAX_SLOTS);
        self.spawn_count = active;
        if super::ruins::Ruin::identify(&self.board).is_none() && tier_side(active) != self.board.side() {
            self.randomize_level(self.seed, true);
        }
    }

    fn missing_opposition(&self) -> bool {
        if self.rules.team_preset != TeamPreset::Custom
            || self.rules.play_mode != PlayMode::TeamDeathmatch
            || super::ruins::Ruin::identify(&self.board).is_none()
        {
            return false;
        }
        let mut teams = self.slots.iter().enumerate().filter(|(_, s)| s.role != Role::Empty)
            .map(|(i, _)| self.rules.teams[i]);
        teams.next().is_some_and(|first| teams.all(|t| t == first))
    }

    fn can_start(&self, tuning: &Tuning, profiles: &WeaponProfiles) -> bool {
        let active_slots: Vec<Slot> = self
            .slots
            .iter()
            .copied()
            .filter(|s| s.role != Role::Empty)
            .collect();
        let spawns: Vec<IVec2> = active_slots.iter().map(|s| s.tile).collect();
        active_slots.len() >= 2
            && !self.missing_opposition()
            && self.board.connected_spawns(&spawns)
            && active_slots.iter().all(|s| {
                if self.rules.play_mode == PlayMode::ControlPoint || s.role.is_bot() {
                    return true;
                }
                if matches!(
                    s.weapon,
                    WeaponKind::Dagger | WeaponKind::Saber | WeaponKind::Spear
                ) {
                    let melee = profiles.melee(s.weapon);
                    return Module::ALL.into_iter().any(|m| melee.enabled(m));
                }
                let gun = match s.weapon {
                    WeaponKind::Shotgun => tuning.shotgun,
                    k => k
                        .asset_index()
                        .map_or(tuning.carbine, |i| tuning.catalog[i]),
                };
                FireMode::ALL.iter().any(|&m| gun.mode_enabled(m))
            })
    }

    pub fn update(&mut self, p: Vec2, tuning: &Tuning, profiles: &WeaponProfiles) -> Action {
        let click = is_mouse_button_pressed(MouseButton::Left);
        if let Some((input, replace)) = &mut self.seed_edit {
            edit_seed_text(input, replace, true);
            if is_key_pressed(KeyCode::Escape) || click && SEED_CANCEL.contains(p) {
                self.seed_edit = None;
            } else if (is_key_pressed(KeyCode::Enter) || click && SEED_APPLY.contains(p))
                && let Ok(seed) = input.parse::<u64>()
            {
                self.randomize_level(seed, true);
                self.seed_edit = None;
            }
            return Action::Edit;
        }
        if self.preset_modal {
            if is_key_pressed(KeyCode::Escape) || (click && PRESET_MODAL_CLOSE.contains(p)) {
                self.preset_modal = false;
                return Action::Edit;
            }
            if click && !PRESET_MODAL_RECT.contains(p) {
                self.preset_modal = false;
                return Action::Edit;
            }
            if click {
                for slot in 0..super::preset::COUNT {
                    let row = preset_row_rect(slot);
                    let save_r = Rect::new(row.right() - 144., row.y + 3., 44., 19.);
                    let load_r = Rect::new(row.right() - 96., row.y + 3., 44., 19.);
                    let clear_r = Rect::new(row.right() - 48., row.y + 3., 44., 19.);
                    let has_data = super::preset::metadata(slot).is_some();
                    if save_r.contains(p) {
                        self.preset_slot = slot;
                        let notice = match super::preset::save(slot, self.setup()) {
                            Ok(()) => (
                                "SAVED TO PRESET (REBUILD EMBEDS IN EXE)",
                                "已保存至预设槽位（重新编译将内置进EXE）",
                            ),
                            Err(_) => ("SAVE FAILED", "保存失败"),
                        };
                        self.notice = Some((notice.0, notice.1, get_time() + 2.8));
                        return Action::Edit;
                    }
                    if has_data && load_r.contains(p) {
                        self.preset_slot = slot;
                        let notice = match super::preset::load(slot) {
                            Ok(setup) => {
                                self.load_setup(setup);
                                self.selected = setup.human().unwrap_or(self.selected);
                                self.preset_modal = false;
                                ("PRESET LOADED", "已读取预设布置")
                            }
                            Err(_) => ("CANNOT LOAD PRESET", "预设文件损坏或缺失"),
                        };
                        self.notice = Some((notice.0, notice.1, get_time() + 2.5));
                        return Action::Edit;
                    }
                    if has_data && clear_r.contains(p) {
                        let _ = super::preset::clear(slot);
                        self.notice = Some(("PRESET CLEARED", "已清空该预设槽位", get_time() + 2.0));
                        return Action::Edit;
                    }
                }
            }
            return Action::Edit;
        }
        if click && MAP_PICK.contains(p) {
            self.brush.finish(self.board, self.slots);
            let next = super::ruins::Ruin::next(super::ruins::Ruin::identify(&self.board));
            self.replace_level(next, self.seed, true);
            return Action::Edit;
        }
        if click && SEED_BUTTON.contains(p) {
            self.brush.finish(self.board, self.slots);
            self.seed_edit = Some((self.seed.to_string(), true));
            return Action::Edit;
        }
        if is_key_pressed(KeyCode::Escape) {
            if self.tab != EditorTab::Fighters {
                self.tab = EditorTab::Fighters;
                self.brush.finish(self.board, self.slots);
                return Action::Edit;
            }
            return Action::Menu;
        }

        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        if ctrl && is_key_pressed(KeyCode::Z) && !shift {
            self.brush.undo(&mut self.board, &mut self.slots);
            self.board_dirty = true;
            return Action::Edit;
        }
        if ctrl && (is_key_pressed(KeyCode::Y) || shift && is_key_pressed(KeyCode::Z)) {
            self.brush.redo(&mut self.board, &mut self.slots);
            self.board_dirty = true;
            return Action::Edit;
        }

        let left = is_mouse_button_down(MouseButton::Left);
        let right = is_mouse_button_down(MouseButton::Right);
        if !(left || right) || !ARENA.contains(p) {
            self.brush.finish(self.board, self.slots);
        }

        if self.tab == EditorTab::Map && ARENA.contains(p) {
            let side = self.board.side() as i32;
            let tile = ((p - ARENA.point()) * (side as f32 / ARENA.w))
                .floor()
                .as_ivec2()
                .clamp(IVec2::ZERO, IVec2::splat(side - 1));
            if self.tool == Placeable::Spawn {
                if click {
                    if let Some(existing) = self
                        .slots
                        .iter()
                        .position(|s| s.role != Role::Empty && s.tile == tile)
                    {
                        self.selected = existing;
                    } else if self.board.cell_kind(tile) != CellKind::Floor {
                        self.notice = Some((
                            "PLACE SPAWNS ON FLOOR TILES",
                            "出生点只能放在地板格上",
                            get_time() + 1.8,
                        ));
                    } else {
                        self.brush.push_undo((self.board, self.slots));
                        let target_slot = self
                            .slots
                            .iter()
                            .position(|s| s.role == Role::Empty)
                            .unwrap_or(self.selected);
                        if self.slots[target_slot].role == Role::Empty {
                            self.slots[target_slot].role =
                                if self.slots.iter().any(|s| s.role == Role::Human) {
                                    default_author_role()
                                } else {
                                    Role::Human
                                };
                        }
                        self.slots[target_slot].tile = tile;
                        self.selected = target_slot;
                    }
                    return Action::Edit;
                }
                if is_mouse_button_pressed(MouseButton::Right)
                    && let Some(existing) = self
                        .slots
                        .iter()
                        .position(|s| s.role != Role::Empty && s.tile == tile)
                {
                    if self.slots.iter().filter(|s| s.role != Role::Empty).count() > 2 {
                        self.brush.push_undo((self.board, self.slots));
                        self.slots[existing].role = Role::Empty;
                    } else {
                        self.notice = Some((
                            "KEEP AT LEAST TWO FIGHTERS",
                            "至少保留两名角色出生点",
                            get_time() + 1.8,
                        ));
                    }
                    return Action::Edit;
                }
            } else if let Some(tool_kind) = self.tool.cell_kind()
                && (left || right)
                && (self.brush.stroke.is_some()
                    || is_mouse_button_pressed(MouseButton::Left)
                    || is_mouse_button_pressed(MouseButton::Right))
            {
                let kind = if right { CellKind::Floor } else { tool_kind };
                let ok = if !right && click && shift
                    && let Some(from) = self.last_line_tile
                {
                    self.brush.push_undo((self.board, self.slots));
                    Brush::paint_segment(&mut self.board, self.slots, from, tile, kind)
                } else {
                    self.brush.paint(&mut self.board, self.slots, tile, kind)
                };
                if !right {
                    self.last_line_tile = Some(tile);
                }
                self.board_dirty = true;
                if !ok {
                    self.notice = Some((
                        "MOVE OR REMOVE SPAWN FIRST",
                        "请先移开或删除该格上的出生点",
                        get_time() + 1.8,
                    ));
                }
                return Action::Edit;
            }
        }

        if !click {
            return Action::Edit;
        }
        if SAVE.contains(p) || LOAD.contains(p) {
            self.brush.finish(self.board, self.slots);
            self.preset_modal = true;
            self.notice = None;
            return Action::Edit;
        }
        if TAB_FIGHTERS.contains(p) {
            self.tab = EditorTab::Fighters;
            self.brush.finish(self.board, self.slots);
            return Action::Edit;
        }
        if TAB_MAP.contains(p) {
            self.tab = EditorTab::Map;
            if self.rules.play_mode != PlayMode::Legacy && self.tool == Placeable::Spawn {
                self.tool = Placeable::Boundary;
            }
            self.brush.finish(self.board, self.slots);
            return Action::Edit;
        }
        if TAB_RULES.contains(p) {
            self.tab = EditorTab::Rules;
            self.brush.finish(self.board, self.slots);
            return Action::Edit;
        }
        if MENU.contains(p) {
            self.brush.finish(self.board, self.slots);
            return Action::Menu;
        }
        if BACK.contains(p) {
            return Action::Training;
        }
        if PLAY.contains(p) && self.can_start(tuning, profiles) {
            return Action::Start(self.setup());
        }

        if self.tab == EditorTab::Rules {
            if MODE_PICK.contains(p) && (super::ruins::Ruin::identify(&self.board).is_some()
                || self.rules.play_mode == PlayMode::ControlPoint)
            {
                self.rules.play_mode = if self.rules.play_mode == PlayMode::ControlPoint {
                    self.rules.team_preset = TeamPreset::Solo;
                    PlayMode::TeamDeathmatch
                } else {
                    PlayMode::ControlPoint
                };
                self.rules.apply_for_board(&self.board, &self.slots);
                return Action::Edit;
            }
            let active_cnt = self.active_spawns().len();
            if self.rules.play_mode == PlayMode::TeamDeathmatch {
                let presets = [
                    TeamPreset::Solo,
                    TeamPreset::Duo,
                    TeamPreset::Squad,
                    TeamPreset::Custom,
                ];
                for (idx, preset_kind) in presets.into_iter().enumerate() {
                    if preset_pill(idx).contains(p) {
                        if preset_kind == TeamPreset::Duo && active_cnt < 4 {
                            self.notice = Some((
                                "DUO REQUIRES >= 4 FIGHTERS",
                                "两人组队至少需要 4 名角色",
                                get_time() + 2.2,
                            ));
                        } else if preset_kind == TeamPreset::Squad && active_cnt < 8 {
                            self.notice = Some((
                                "SQUAD REQUIRES >= 8 FIGHTERS",
                                "四人组队至少需要 8 名角色",
                                get_time() + 2.2,
                            ));
                        } else {
                            self.rules.team_preset = preset_kind;
                            self.rules.apply_for_board(&self.board, &self.slots);
                        }
                        return Action::Edit;
                    }
                }
                let step = if shift { 50 } else { 10 };
                if KILLS_DEC.contains(p) {
                    self.config.target_kills =
                        self.config.target_kills.saturating_sub(step).max(10);
                    return Action::Edit;
                }
                if KILLS_INC.contains(p) {
                    self.config.target_kills =
                        self.config.target_kills.saturating_add(step).min(500);
                    return Action::Edit;
                }
                for a in crate::attachments::AttachmentKind::ALL {
                    if part_button(a.index()).contains(p) {
                        self.config.crate_pool ^= super::combat::excluded_part(a);
                        return Action::Edit;
                    }
                }
                if INT_DEC.contains(p) {
                    self.config.crate_interval =
                        self.config.crate_interval.saturating_sub(5).max(5);
                    return Action::Edit;
                }
                if INT_INC.contains(p) {
                    self.config.crate_interval =
                        self.config.crate_interval.saturating_add(5).min(60);
                    return Action::Edit;
                }
                if CNT_DEC.contains(p) && self.config.crate_count > 1 {
                    self.config.crate_count -= 1;
                    return Action::Edit;
                }
                if CNT_INC.contains(p) && self.config.crate_count < 6 {
                    self.config.crate_count += 1;
                    return Action::Edit;
                }
            } else {
                for idx in 0..3 {
                    if zone_cnt_pill(idx).contains(p) {
                        self.rules.zone_count = (idx + 1) as u8;
                        return Action::Edit;
                    }
                }
            }
            return Action::Edit;
        }

        if self.tab == EditorTab::Map {
            if SPAWN_DEC.contains(p) && self.spawn_count > 2 {
                self.spawn_count -= 1;
                self.replace_level(super::ruins::Ruin::identify(&self.board), self.seed, true);
                return Action::Edit;
            }
            if SPAWN_INC.contains(p) && self.spawn_count < MAX_SLOTS {
                self.spawn_count += 1;
                self.replace_level(super::ruins::Ruin::identify(&self.board), self.seed, true);
                return Action::Edit;
            }
            if RANDOM_LEVEL.contains(p) {
                let next_seed = u64::from(rand::gen_range(0u32, u32::MAX));
                self.randomize_level(next_seed, true);
                return Action::Edit;
            }
            if BLANK_LEVEL.contains(p) {
                self.set_blank();
                return Action::Edit;
            }
            let tools: &[Placeable] = if self.rules.play_mode == PlayMode::Legacy {
                &Placeable::ALL
            } else {
                &Placeable::TERRAIN
            };
            for (idx, &tool) in tools.iter().enumerate() {
                if palette_rect(idx).contains(p) {
                    self.tool = tool;
                    return Action::Edit;
                }
            }
            if SEAL_BOUNDS.contains(p) {
                let mut probe = self.board;
                if !probe.seal_exterior() {
                    self.notice = Some((
                        "FRAME A CLOSED BOUNDARY FIRST",
                        "请先用边界墙围出封闭区域",
                        get_time() + 2.0,
                    ));
                } else if self
                    .active_spawns()
                    .iter()
                    .any(|&tile| probe.cell_kind(tile) != CellKind::Floor)
                {
                    self.notice = Some((
                        "MOVE SPAWNS INSIDE BOUNDARY FIRST",
                        "请先把所有出生点移入边界内部",
                        get_time() + 2.0,
                    ));
                } else {
                    self.brush.push_undo((self.board, self.slots));
                    self.board = probe;
                    self.board_dirty = true;
                    self.notice = Some(("EXTERIOR SEALED", "已将边界外设为界外空", get_time() + 2.0));
                }
                return Action::Edit;
            }
            if UNDO.contains(p) {
                self.brush.undo(&mut self.board, &mut self.slots);
                self.board_dirty = true;
                return Action::Edit;
            }
            if REDO.contains(p) {
                self.brush.redo(&mut self.board, &mut self.slots);
                self.board_dirty = true;
                return Action::Edit;
            }
            return Action::Edit;
        }

        // Fighters tab interactions
        for i in 0..MAX_SLOTS {
            if slot_pill(i).contains(p) {
                self.selected = i;
                return Action::Edit;
            }
            if self.rules.play_mode == PlayMode::Legacy && self.slots[i].role != Role::Empty {
                let marker = screen(&self.board, center(self.slots[i].tile));
                if Rect::new(marker.x - 9., marker.y - 9., 18., 18.).contains(p) {
                    self.selected = i;
                }
            }
        }
        let i = self.selected;
        let mut count_changed = false;
        if column(0, 83.).contains(p) {
            if self.slots[i].role != Role::Empty {
                count_changed = true;
            }
            self.slots[i].role = Role::Empty;
        }
        let next_free_tile = |slots: &[Slot; MAX_SLOTS], board: &Board, current: IVec2| {
            let used: Vec<IVec2> = slots
                .iter()
                .filter(|s| s.role != Role::Empty)
                .map(|s| s.tile)
                .collect();
            if board.in_bounds(current) && !board.wall(current) && !used.contains(&current) {
                return Some(current);
            }
            let side = board.side() as i32;
            (0..side)
                .flat_map(|y| (0..side).map(move |x| ivec2(x, y)))
                .find(|&t| !board.wall(t) && !used.contains(&t))
        };
        if column(1, 83.).contains(p)
            && let Some(tile) = next_free_tile(&self.slots, &self.board, self.slots[i].tile)
        {
            if self.slots[i].role == Role::Empty {
                count_changed = true;
            }
            for s in &mut self.slots {
                if s.role == Role::Human {
                    s.role = Role::Empty;
                }
            }
            self.slots[i].tile = tile;
            self.slots[i].role = Role::Human;
        }
        if column(2, 83.).contains(p)
            && !self.slots[i].role.is_bot()
            && let Some(tile) = next_free_tile(&self.slots, &self.board, self.slots[i].tile)
        {
            if self.slots[i].role == Role::Empty {
                count_changed = true;
            }
            self.slots[i].tile = tile;
            self.slots[i].role = default_author_role();
        }
        if count_changed {
            self.sync_tier_if_crossed();
            self.rules.apply_for_board(&self.board, &self.slots);
        }
        if self.slots[i].role.is_bot() {
            let authors = crate::bots::list_packages();
            if !authors.is_empty() {
                let page_count = authors.len().div_ceil(8).max(1);
                self.bot_author_page = self.bot_author_page.min(page_count - 1);
                if authors.len() > 8 && BOT_PAGE_PREV.contains(p) {
                    self.bot_author_page = (self.bot_author_page + page_count - 1) % page_count;
                    return Action::Edit;
                }
                if authors.len() > 8 && BOT_PAGE_NEXT.contains(p) {
                    self.bot_author_page = (self.bot_author_page + 1) % page_count;
                    return Action::Edit;
                }
                if BOT_APPLY_TEAM.contains(p) {
                    let chosen_role = self.slots[i].role;
                    let my_team = self.rules.teams[i];
                    for j in 0..MAX_SLOTS {
                        if self.slots[j].role.is_bot() && self.rules.teams[j] == my_team {
                            self.slots[j].role = chosen_role;
                        }
                    }
                    self.notice = Some((
                        "APPLIED BOT TO TEAM",
                        "已将该人机应用到同队全部人机位",
                        get_time() + 1.8,
                    ));
                    return Action::Edit;
                }
                let start = self.bot_author_page * 8;
                for (vis_idx, &author) in authors.iter().skip(start).take(8).enumerate() {
                    if bot_grid_rect(vis_idx).contains(p) {
                        self.slots[i].role = Role::Author(author);
                        return Action::Edit;
                    }
                }
            } else {
                let levels = [Level::Easy, Level::Medium, Level::Hard];
                for (vis_idx, &lv) in levels.iter().enumerate() {
                    if bot_grid_rect(vis_idx).contains(p) {
                        self.slots[i].role = Role::Bot(lv);
                        return Action::Edit;
                    }
                }
            }
        }
        if !(self.rules.play_mode == PlayMode::ControlPoint && super::ruins::Ruin::identify(&self.board).is_some())
            && self.slots[i].role != Role::Empty && (TEAM_DEC.contains(p) || TEAM_INC.contains(p)) {
            let max_teams = if self.rules.play_mode == PlayMode::ControlPoint {
                2u8
            } else {
                self.active_spawns().len().clamp(2, MAX_SLOTS) as u8
            };
            let cur = self.rules.teams[i] % max_teams;
            self.rules.teams[i] = if TEAM_DEC.contains(p) {
                (cur + max_teams - 1) % max_teams
            } else {
                (cur + 1) % max_teams
            };
            if self.rules.play_mode == PlayMode::TeamDeathmatch {
                self.rules.team_preset = TeamPreset::Custom;
            }
        }
        Action::Edit
    }

    pub fn draw(
        &mut self,
        p: Vec2,
        lang: Language,
        _art: &WeaponSprites,
        tuning: &Tuning,
        profiles: &WeaponProfiles,
    ) {
        self.ensure_board_cache();
        let tr = |en, zh| lang.text(en, zh);
        draw_vgrad_rect(
            Rect::new(0., 0., 480., 270.),
            color_u8!(11, 17, 28, 255),
            color_u8!(6, 9, 16, 255),
        );

        // Top command bar
        let top_bar = Rect::new(0., 0., 480., 23.);
        draw_vgrad_rect(
            top_bar,
            color_u8!(20, 29, 44, 255),
            color_u8!(11, 17, 28, 255),
        );
        draw_line(0., 23., 480., 23., 0.7, HAIRLINE);
        draw_rectangle(9.5, 9.5, 3.0, 3.0, GOLD);
        fitted(tr("Editor", "编辑模式"), 16., 7.5, 49., IVORY);

        self.draw_board();
        if self.tab == EditorTab::Map && ARENA.contains(p) {
            let unit = ARENA.w / self.board.side() as f32;
            let tile = ((p - ARENA.point()) / unit).floor();
            let corner = ARENA.point() + tile * unit;
            draw_rectangle(corner.x, corner.y, unit, unit, Color::new(1.0, 0.86, 0.54, 0.20));
            draw_rectangle_lines(corner.x, corner.y, unit, unit, 0.9, GOLD);
        }

        fitted_button(SAVE, tr("SAVE", "保存布置"), p, false, true);
        fitted_button(LOAD, tr("LOAD", "读取布置"), p, false, true);

        let ruin = super::ruins::Ruin::identify(&self.board);
        let text = ruin.map_or_else(|| tr("Presets >", "预设地图 >").to_owned(),
            |r| format!("{} > {}", r.title(), if super::ruins::Ruin::next(ruin).is_none() { tr("Random", "随机") } else { "" }));
        fitted_button(MAP_PICK, &text, p, ruin.is_some(), true);
        let seed_hov = SEED_BUTTON.contains(p);
        draw_rectangle(
            SEED_BUTTON.x,
            SEED_BUTTON.y,
            SEED_BUTTON.w,
            SEED_BUTTON.h,
            WELL_BG,
        );
        draw_hairline_rect(
            SEED_BUTTON,
            if seed_hov {
                with_alpha(BORDER_GOLD, 0.85)
            } else {
                HAIRLINE
            },
        );
        fitted(
            &ruin.map_or_else(|| format!("# {}", self.seed), |r| r.hint().to_owned()),
            SEED_BUTTON.x + 6.,
            SEED_BUTTON.y + 4.5,
            SEED_BUTTON.w - 12.,
            if seed_hov { GOLD } else { IVORY },
        );

        // Unified right inspector card
        let inspector = Rect::new(241., 24., 234., 238.);
        draw_soft_shadow(inspector, 3.0, 0.34);
        draw_vgrad_rect(inspector, PANEL_TOP, PANEL_BOT);
        draw_hairline_rect(inspector, HAIRLINE);
        draw_rectangle(
            inspector.x + 1.0,
            inspector.y + 0.6,
            inspector.w - 2.0,
            0.7,
            SPECULAR,
        );
        draw_corner_ticks(inspector, 3.5, with_alpha(BORDER_GOLD, 0.72));

        // Segmented tabs inside recessed trough
        let tab_trough = Rect::new(245., 24.5, 226., 20.);
        draw_rectangle(tab_trough.x, tab_trough.y, tab_trough.w, tab_trough.h, WELL_BG);
        draw_hairline_rect(tab_trough, HAIRLINE);
        for (rect_t, lbl, active_t) in [
            (TAB_FIGHTERS, tr("Fighters", "角色布置"), self.tab == EditorTab::Fighters),
            (TAB_MAP, tr("Map tools", "地图绘制"), self.tab == EditorTab::Map),
            (TAB_RULES, tr("Mode", "模式规则"), self.tab == EditorTab::Rules),
        ] {
            let hov = rect_t.contains(p);
            if active_t {
                draw_vgrad_rect(rect_t, CARD_TOP, CARD_BOT);
                draw_hairline_rect(rect_t, with_alpha(BORDER_GOLD, 0.72));
                draw_rectangle(rect_t.x + 2.0, rect_t.bottom() - 1.6, rect_t.w - 4.0, 1.6, GOLD);
            } else if hov {
                draw_rectangle(rect_t.x, rect_t.y, rect_t.w, rect_t.h, Color::new(0.20, 0.30, 0.42, 0.32));
            }
            let sc = ((rect_t.w - 8.0) / width(lbl, 1.0).max(1.0)).min(0.92);
            let tw = width(lbl, sc);
            let th = crate::pixel_text::height(lbl, sc);
            label_shadow(
                lbl,
                (rect_t.x + (rect_t.w - tw) * 0.5).round(),
                (rect_t.y + (rect_t.h - th) * 0.5).round(),
                sc,
                if active_t {
                    IVORY
                } else if hov {
                    TEXT
                } else {
                    MUTED
                },
            );
        }

        let ready = self.can_start(tuning, profiles);
        let active_spawns = self.active_spawns();

        if self.tab == EditorTab::Fighters {
            let team_colored = self.rules.play_mode == PlayMode::ControlPoint
                || self.rules.team_preset != TeamPreset::Solo;
            for i in 0..MAX_SLOTS {
                let r = slot_pill(i);
                let active = self.slots[i].role != Role::Empty;
                let selected = i == self.selected;
                let hov = r.contains(p);
                let accent = if team_colored && active {
                    team_color(self.rules.teams[i])
                } else {
                    ACCENTS[i]
                };
                if selected {
                    draw_rectangle(r.x, r.y, r.w, r.h, accent);
                    draw_hairline_rect(r, IVORY);
                } else if active {
                    draw_vgrad_rect(r, CARD_TOP, CARD_BOT);
                    draw_hairline_rect(r, with_alpha(accent, if hov { 0.95 } else { 0.55 }));
                    draw_rectangle(r.x + 1.0, r.y, r.w - 2.0, 1.4, accent);
                } else {
                    draw_rectangle(
                        r.x,
                        r.y,
                        r.w,
                        r.h,
                        if hov {
                            color_u8!(26, 38, 54, 220)
                        } else {
                            color_u8!(11, 16, 26, 175)
                        },
                    );
                    if hov {
                        draw_hairline_rect(r, HAIRLINE);
                    }
                }
                let id_w = width(IDS[i], 0.72);
                let txt_col = if selected {
                    INK
                } else if active {
                    accent
                } else if hov {
                    IVORY
                } else {
                    color_u8!(88, 106, 124, 200)
                };
                label(
                    IDS[i],
                    (r.x + (r.w - id_w) * 0.5).round(),
                    r.y + 2.,
                    0.72,
                    txt_col,
                );
            }
            label_shadow(tr("Occupant", "放置角色"), 246., 71.5, 0.88, MUTED);
            let occ_trough = Rect::new(245., 82., 226., 21.);
            draw_rectangle(occ_trough.x, occ_trough.y, occ_trough.w, occ_trough.h, WELL_BG);
            draw_hairline_rect(occ_trough, HAIRLINE);
            let slot = self.slots[self.selected];
            for (n, name) in [tr("Empty", "空位"), tr("Player", "玩家"), tr("Bot", "人机")]
                .into_iter()
                .enumerate()
            {
                let selected = matches!(
                    (slot.role, n),
                    (Role::Empty, 0) | (Role::Human, 1) | (Role::Bot(_) | Role::Author(_), 2)
                );
                let accent = match n {
                    1 => AQUA,
                    2 => GOLD,
                    _ => color_u8!(132, 152, 172, 255),
                };
                accent_button(column(n, 83.), name, p, accent, selected, true);
            }
            let bot = slot.role.is_bot();
            label_shadow(tr("Bot Author", "人机作者"), 246., 106.5, 0.88, MUTED);
            let authors = crate::bots::list_packages();
            if !authors.is_empty() {
                let page_count = authors.len().div_ceil(8).max(1);
                let page = self.bot_author_page.min(page_count - 1);
                if authors.len() > 8 {
                    fitted_button(BOT_PAGE_PREV, "<", p, false, bot);
                    fitted_button(BOT_PAGE_NEXT, ">", p, false, bot);
                }
                accent_button(
                    BOT_APPLY_TEAM,
                    tr("Apply to Team", "整队套用"),
                    p,
                    AQUA,
                    false,
                    bot,
                );
                let start = page * 8;
                for (vis_idx, &author) in authors.iter().skip(start).take(8).enumerate() {
                    let selected_author = bot
                        && slot
                            .role
                            .author()
                            .is_some_and(|cur| cur.eq_ignore_ascii_case(author));
                    let short = crate::view::short_bot_label(author);
                    let pcol = platform_accent(&short);
                    bot_author_card(
                        bot_grid_rect(vis_idx),
                        &short,
                        p,
                        pcol,
                        selected_author,
                        bot,
                    );
                }
            } else {
                for (vis_idx, lv) in [Level::Easy, Level::Medium, Level::Hard].into_iter().enumerate() {
                    let selected_lv = bot && slot.role.bot_level() == Some(lv);
                    bot_author_card(
                        bot_grid_rect(vis_idx),
                        level_name(lv, lang),
                        p,
                        GOLD,
                        selected_lv,
                        bot,
                    );
                }
            }

            let has_role = slot.role != Role::Empty;
            let max_teams = if self.rules.play_mode == PlayMode::ControlPoint {
                2u8
            } else {
                active_spawns.len().clamp(2, MAX_SLOTS) as u8
            };
            let team_idx = self.rules.teams[self.selected] % max_teams;
            let t_color = if has_role {
                team_color(team_idx)
            } else {
                MUTED
            };
            label_shadow(tr("Faction", "阵营"), 246., 204.5, 0.88, MUTED);
            let adjustable = has_role && !(ruin.is_some() && self.rules.play_mode == PlayMode::ControlPoint);
            button(TEAM_DEC, "<", p, false, adjustable);
            draw_rectangle(TEAM_BOX.x, TEAM_BOX.y, TEAM_BOX.w, TEAM_BOX.h, WELL_BG);
            if has_role {
                draw_hgrad_rect(
                    TEAM_BOX,
                    with_alpha(t_color, 0.20),
                    with_alpha(t_color, 0.03),
                );
            }
            draw_hairline_rect(
                TEAM_BOX,
                if has_role {
                    with_alpha(t_color, 0.78)
                } else {
                    HAIRLINE
                },
            );
            let team_txt = if has_role {
                match lang {
                    Language::English => format!("Team {}", team_idx + 1),
                    Language::SimplifiedChinese => format!("阵营 {}", team_idx + 1),
                }
            } else {
                "-".to_owned()
            };
            let tw = width(&team_txt, 0.90).min(TEAM_BOX.w - 18.);
            if has_role {
                draw_circle(
                    (TEAM_BOX.center().x - tw * 0.5 - 5.0).max(TEAM_BOX.x + 8.0),
                    TEAM_BOX.center().y,
                    2.4,
                    t_color,
                );
            }
            fitted(
                &team_txt,
                TEAM_BOX.center().x - tw * 0.5 + if has_role { 3.0 } else { 0.0 },
                TEAM_BOX.y + 4.5,
                TEAM_BOX.w - 16.,
                t_color,
            );
            button(TEAM_INC, ">", p, false, adjustable);

            let err_hint = if !self.board.connected_spawns(&active_spawns) && active_spawns.len() >= 2 {
                Some(tr(
                    "Connect all spawn points on Floor tiles",
                    "请确保所有出生点之间地板连通",
                ))
            } else if active_spawns.len() < 2 {
                Some(tr("Place at least two fighters", "请至少放置两名角色"))
            } else if !ready {
                Some(tr(
                    "Select a weapon with an attack",
                    "请选择已启用攻击能力的武器",
                ))
            } else {
                None
            };
            let hint = self
                .notice
                .filter(|(_, _, until)| get_time() < *until)
                .map(|(en, zh, _)| tr(en, zh))
                .or(err_hint);
            if let Some(h) = hint {
                fitted(h, 246., 221., 224., GOLD);
            }
        } else if self.tab == EditorTab::Map {
            button(SPAWN_DEC, "-", p, false, self.spawn_count > 2);
            draw_rectangle(
                SPAWN_COUNT_BOX.x,
                SPAWN_COUNT_BOX.y,
                SPAWN_COUNT_BOX.w,
                SPAWN_COUNT_BOX.h,
                WELL_BG,
            );
            draw_hairline_rect(SPAWN_COUNT_BOX, HAIRLINE);
            let count_txt = match lang {
                Language::English => format!("{}P", self.spawn_count),
                Language::SimplifiedChinese => format!("{}人", self.spawn_count),
            };
            let cw = width(&count_txt, 0.90);
            label_shadow(
                &count_txt,
                (SPAWN_COUNT_BOX.center().x - cw * 0.5).round(),
                SPAWN_COUNT_BOX.y + 5.5,
                0.90,
                IVORY,
            );
            button(SPAWN_INC, "+", p, false, self.spawn_count < MAX_SLOTS);
            accent_button(RANDOM_LEVEL, tr("RANDOM", "随机生成"), p, AQUA, true, true);
            fitted_button(BLANK_LEVEL, tr("BLANK", "空白图"), p, false, true);

            let map_meta = match lang {
                Language::English => format!(
                    "Players {} · {} · Shift+Click line",
                    self.spawn_count,
                    tier_label(self.board.side())
                ),
                Language::SimplifiedChinese => format!(
                    "玩家数 {}人 · {} · Shift+点击连线",
                    self.spawn_count,
                    tier_label(self.board.side())
                ),
            };
            fitted(&map_meta, 246., 75., 224., MUTED);
            let tools: &[Placeable] = if self.rules.play_mode == PlayMode::Legacy {
                &Placeable::ALL
            } else {
                &Placeable::TERRAIN
            };
            for (idx, &tool) in tools.iter().enumerate() {
                let r = palette_rect(idx);
                let selected = self.tool == tool;
                let hover = r.contains(p);
                let top = if selected {
                    color_u8!(38, 62, 74, 252)
                } else if hover {
                    color_u8!(36, 52, 74, 248)
                } else {
                    CARD_TOP
                };
                let bot = if selected {
                    color_u8!(22, 42, 52, 252)
                } else if hover {
                    color_u8!(24, 36, 52, 248)
                } else {
                    CARD_BOT
                };
                draw_vgrad_rect(r, top, bot);
                draw_hairline_rect(
                    r,
                    if selected {
                        with_alpha(BORDER_GOLD, 0.92)
                    } else if hover {
                        with_alpha(AQUA, 0.72)
                    } else {
                        HAIRLINE
                    },
                );
                if selected {
                    draw_rectangle(r.x + 1.0, r.y + 2.5, 2.0, r.h - 5.0, GOLD);
                }
                draw_brush_swatch(tool, r.x + 6., r.y + 6.);
                fitted(
                    tool.label(lang),
                    r.x + 18.,
                    r.y + 5.,
                    r.w - 22.,
                    if selected { GOLD } else { TEXT },
                );
            }
            fitted_button(SEAL_BOUNDS, tr("SEAL BOUNDS", "框定界外"), p, false, true);
            fitted_button(
                UNDO,
                tr("UNDO", "撤销"),
                p,
                false,
                !self.brush.undo.is_empty(),
            );
            fitted_button(
                REDO,
                tr("REDO", "重做"),
                p,
                false,
                !self.brush.redo.is_empty(),
            );

            if let Some((en, zh, _)) = self.notice.filter(|(_, _, until)| get_time() < *until) {
                fitted(tr(en, zh), 246., 211., 224., GOLD);
            }
        } else {
            let is_tdm = self.rules.play_mode == PlayMode::TeamDeathmatch;
            fitted(
                if is_tdm { tr("Team size", "组队模式") } else { tr("Two teams", "占点 · 双方") },
                246.,
                52.,
                224.,
                MUTED,
            );
            if ruin.is_some() || !is_tdm {
                fitted_button(MODE_PICK, if is_tdm { tr("TDM >", "团竞 > 占点") }
                    else { tr("Control >", "占点 > 团竞") }, p, false, true);
            }
            let preset_trough = Rect::new(245., 68., 226., 23.);
            draw_rectangle(
                preset_trough.x,
                preset_trough.y,
                preset_trough.w,
                preset_trough.h,
                WELL_BG,
            );
            draw_hairline_rect(preset_trough, HAIRLINE);
            let duo_ok = active_spawns.len() >= 4;
            let squad_ok = active_spawns.len() >= 8;
            let preset_defs = [
                (TeamPreset::Solo, tr("1P Solo", "1人单排"), is_tdm),
                (TeamPreset::Duo, tr("2P Duo", "2人双排"), is_tdm && duo_ok),
                (TeamPreset::Squad, tr("4P Squad", "4人四排"), is_tdm && squad_ok),
                (TeamPreset::Custom, tr("Custom", "自定义"), is_tdm),
            ];
            for (idx, (preset, name, en)) in preset_defs.into_iter().enumerate() {
                let selected = is_tdm && self.rules.team_preset == preset;
                accent_button(preset_pill(idx), name, p, AQUA, selected, en);
            }

            if is_tdm {
                fitted(tr("Total kill limit", "总击杀上限"), 246., 106., 108., MUTED);
                button(KILLS_DEC, "-", p, false, self.config.target_kills > 10);
                draw_rectangle(KILLS_BOX.x, KILLS_BOX.y, KILLS_BOX.w, KILLS_BOX.h, WELL_BG);
                draw_hairline_rect(KILLS_BOX, HAIRLINE);
                let k_text = format!("{}", self.config.target_kills);
                let kw = width(&k_text, 0.92);
                label_shadow(
                    &k_text,
                    (KILLS_BOX.center().x - kw * 0.5).round(),
                    KILLS_BOX.y + 5.,
                    0.92,
                    IVORY,
                );
                button(KILLS_INC, "+", p, false, self.config.target_kills < 500);

                fitted(tr("Airdrops", "空投"), 246., 134., 56., MUTED);
                button(INT_DEC, "-", p, false, self.config.crate_interval > 10);
                draw_rectangle(INT_BOX.x, INT_BOX.y, INT_BOX.w, INT_BOX.h, WELL_BG);
                draw_hairline_rect(INT_BOX, HAIRLINE);
                let int_txt = format!("{}s", self.config.crate_interval);
                let iw = width(&int_txt, 0.88);
                label_shadow(
                    &int_txt,
                    (INT_BOX.center().x - iw * 0.5).round(),
                    INT_BOX.y + 5.,
                    0.88,
                    IVORY,
                );
                button(INT_INC, "+", p, false, self.config.crate_interval < 90);

                button(CNT_DEC, "-", p, false, self.config.crate_count > 1);
                draw_rectangle(CNT_BOX.x, CNT_BOX.y, CNT_BOX.w, CNT_BOX.h, WELL_BG);
                draw_hairline_rect(CNT_BOX, HAIRLINE);
                let cnt_txt = format!("x{}", self.config.crate_count);
                let cw = width(&cnt_txt, 0.88);
                label_shadow(
                    &cnt_txt,
                    (CNT_BOX.center().x - cw * 0.5).round(),
                    CNT_BOX.y + 5.,
                    0.88,
                    IVORY,
                );
                button(CNT_INC, "+", p, false, self.config.crate_count < 6);
                fitted(
                    tr("Airdrop attachments", "空投配件 · 亮色允许"),
                    246.,
                    157.,
                    200.,
                    MUTED,
                );
                for a in crate::attachments::AttachmentKind::ALL {
                    fitted_button(
                        part_button(a.index()),
                        a.short_name(lang),
                        p,
                        self.config.crate_pool & super::combat::excluded_part(a) == 0,
                        true,
                    );
                }
            } else {
                let bal = combat_balance();
                fitted(tr("Active zones", "同场据点数量"), 246., 123., 130., MUTED);
                for idx in 0..3 {
                    let lbl = format!("{}", idx + 1);
                    accent_button(
                        zone_cnt_pill(idx),
                        &lbl,
                        p,
                        AQUA,
                        self.rules.zone_count as usize == idx + 1,
                        true,
                    );
                }
                let line1 = match lang {
                    Language::English => format!(
                        "Target {:.0} · Cycle {:.0}s · R {:.0}",
                        bal.cp_target_score, bal.cp_zone_duration, bal.cp_zone_radius
                    ),
                    Language::SimplifiedChinese => format!(
                        "目标 {:.0}分 · 周期 {:.0}s · 半径 {:.0}",
                        bal.cp_target_score, bal.cp_zone_duration, bal.cp_zone_radius
                    ),
                };
                fitted(&line1, 246., 145., 224., TEXT);
            }

            if let Some((en, zh, _)) = self.notice.filter(|(_, _, until)| get_time() < *until) {
                fitted(tr(en, zh), 246., 215., 224., GOLD);
            }
        }

        fitted_button(MENU, tr("Menu", "主菜单"), p, false, true);
        fitted_button(BACK, tr("Range", "训练场"), p, false, true);
        fitted_button(PLAY, tr("Start match", "开始对局"), p, true, ready);

        let status_bar = Rect::new(9., 252., 224., 14.);
        draw_rectangle(status_bar.x, status_bar.y, status_bar.w, status_bar.h, WELL_BG);
        draw_hairline_rect(status_bar, HAIRLINE);
        let status = if self.missing_opposition() {
            tr("Select at least two teams", "请分配至少两支队伍").to_owned()
        } else if self.tab == EditorTab::Map {
            format!(
                "{}%  ·  {}/{}P  ·  {}",
                self.board.density(),
                active_spawns.len(),
                MAX_SLOTS,
                tr("LMB DRAW / RMB ERASE", "左键放置 / 右键擦除")
            )
        } else if self.rules.play_mode != PlayMode::Legacy {
            format!(
                "{}%  ·  {}/{}P  ·  {}",
                self.board.density(),
                active_spawns.len(),
                MAX_SLOTS,
                tr("CYAN = SPAWN POINTS", "青圈为可选出生点")
            )
        } else {
            format!(
                "{}%  ·  {}/{}P  ·  {}",
                self.board.density(),
                active_spawns.len(),
                MAX_SLOTS,
                tr("CLICK A SPAWN", "点击地图角位")
            )
        };
        fitted(&status, 14., 255., 214., MUTED);

        if self.preset_modal {
            draw_rectangle(0., 0., 480., 270., color_u8!(4, 7, 12, 212));
            draw_soft_shadow(PRESET_MODAL_RECT, 5.0, 0.45);
            draw_vgrad_rect(PRESET_MODAL_RECT, PANEL_TOP, PANEL_BOT);
            draw_hairline_rect(PRESET_MODAL_RECT, with_alpha(BORDER_GOLD, 0.78));
            draw_accent_divider(
                PRESET_MODAL_RECT.x + 28.0,
                PRESET_MODAL_RECT.y + 0.5,
                PRESET_MODAL_RECT.w - 56.0,
                with_alpha(GOLD, 0.85),
            );
            draw_corner_ticks(PRESET_MODAL_RECT, 4.5, GOLD);

            label_shadow(
                tr("DEPLOYMENT PRESETS", "部署布置存取管理"),
                PRESET_MODAL_RECT.x + 11.,
                PRESET_MODAL_RECT.y + 8.,
                1.02,
                GOLD,
            );
            fitted_button(PRESET_MODAL_CLOSE, tr("Close", "关闭"), p, false, true);
            for slot in 0..super::preset::COUNT {
                let row = preset_row_rect(slot);
                let meta = super::preset::metadata(slot);
                let active_slot = slot == self.preset_slot;
                draw_vgrad_rect(row, CARD_TOP, CARD_BOT);
                draw_hairline_rect(
                    row,
                    if active_slot {
                        with_alpha(BORDER_GOLD, 0.85)
                    } else if meta.is_some() {
                        with_alpha(AQUA, 0.35)
                    } else {
                        HAIRLINE
                    },
                );
                draw_rectangle(
                    row.x + 1.0,
                    row.y + 2.5,
                    2.0,
                    row.h - 5.0,
                    if active_slot {
                        GOLD
                    } else if meta.is_some() {
                        AQUA
                    } else {
                        BORDER_DIM
                    },
                );
                let badge = Rect::new(row.x + 6., row.y + 4.5, 16., 16.);
                draw_rectangle(badge.x, badge.y, badge.w, badge.h, WELL_BG);
                draw_hairline_rect(badge, if meta.is_some() { with_alpha(BORDER_GOLD, 0.65) } else { HAIRLINE });
                let num = format!("#{}", slot + 1);
                label_shadow(
                    &num,
                    badge.x + (badge.w - width(&num, 0.82)) * 0.5,
                    badge.y + 3.,
                    0.82,
                    if meta.is_some() { GOLD } else { MUTED },
                );
                if let Some((setup, stamp)) = &meta {
                    let cnt = setup.slots.iter().filter(|s| s.role != Role::Empty).count();
                    let info = format!(
                        "{cnt}{} · {} · {stamp}",
                        tr("P", "人"),
                        tier_label(setup.board.side())
                    );
                    fitted(&info, row.x + 27., row.y + 8., row.w - 179., TEXT);
                } else {
                    fitted(
                        tr("Empty preset slot", "空槽位 · 点击右侧保存当前布置"),
                        row.x + 27.,
                        row.y + 8.,
                        row.w - 179.,
                        MUTED,
                    );
                }
                let save_r = Rect::new(row.right() - 144., row.y + 3., 44., 19.);
                let load_r = Rect::new(row.right() - 96., row.y + 3., 44., 19.);
                let clear_r = Rect::new(row.right() - 48., row.y + 3., 44., 19.);
                fitted_button(save_r, tr("Save", "保存"), p, false, true);
                accent_button(load_r, tr("Load", "读取"), p, AQUA, meta.is_some(), meta.is_some());
                accent_button(clear_r, tr("Del", "清空"), p, CORAL, false, meta.is_some());
            }
            let foot = self
                .notice
                .filter(|(_, _, until)| get_time() < *until)
                .map_or_else(
                    || {
                        tr(
                            "Saves also write config/presets/ to embed in EXE on rebuild",
                            "保存时同步写入 config/presets/，重新编译即可打入 EXE 给别人玩",
                        )
                    },
                    |(en, zh, _)| tr(en, zh),
                );
            fitted(foot, 46., 224., 388., MUTED);
        }

        if let Some((input, replace)) = &self.seed_edit {
            draw_rectangle(0., 0., 480., 270., color_u8!(4, 7, 12, 210));
            let modal = Rect::new(121., 76., 238., 114.);
            draw_soft_shadow(modal, 4.5, 0.44);
            draw_vgrad_rect(modal, PANEL_TOP, PANEL_BOT);
            draw_hairline_rect(modal, with_alpha(BORDER_GOLD, 0.72));
            draw_corner_ticks(modal, 4.0, GOLD);
            label_shadow(tr("Arena seed", "竞技场种子"), 133., 85., 1.15, GOLD);
            draw_rectangle(133., 103., 214., 25., WELL_BG);
            draw_hairline_rect(Rect::new(133., 103., 214., 25.), AQUA);
            if *replace {
                draw_rectangle(
                    138.,
                    107.,
                    width(input, 1.) + 4.,
                    16.,
                    color_u8!(42, 74, 82, 255),
                );
            }
            label_shadow(input, 140., 112., 1., IVORY);
            if !*replace && get_time() % 1. < 0.55 {
                draw_rectangle(141. + width(input, 1.), 108., 1., 14., AQUA);
            }
            let valid = input.parse::<u64>().is_ok();
            let hint = if valid {
                tr("Rebuild map & spawns", "按种子重建地图形状与出生点")
            } else {
                tr("Enter a valid 64-bit seed", "请输入有效的 64 位无符号整数")
            };
            fitted(hint, 133., 136., 214., MUTED);
            button(SEED_CANCEL, tr("Cancel", "取消"), p, false, true);
            button(SEED_APPLY, tr("Generate", "生成地图"), p, true, valid);
        }
    }

    fn draw_board(&self) {
        let bezel = Rect::new(ARENA.x - 1.5, ARENA.y - 1.5, ARENA.w + 3., ARENA.h + 3.);
        draw_soft_shadow(bezel, 3.0, 0.35);
        draw_rectangle(bezel.x, bezel.y, bezel.w, bezel.h, WELL_BG);
        if let Some(tex) = &self.board_tex {
            draw_texture_ex(
                tex,
                ARENA.x,
                ARENA.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(ARENA.w, ARENA.h)),
                    ..Default::default()
                },
            );
        } else {
            draw_rectangle(
                ARENA.x,
                ARENA.y,
                ARENA.w,
                ARENA.h,
                color_u8!(34, 53, 55, 255),
            );
        }
        draw_hairline_rect(bezel, with_alpha(BORDER_GOLD, 0.62));
        draw_corner_ticks(bezel, 4.0, with_alpha(GOLD, 0.85));
        for (idx, &tile) in self.preview_spawns.iter().enumerate() {
            let pos = screen(&self.board, center(tile));
            let rad = if self.preview_spawns.len() > 16 { 4.3 } else { 5.2 };
            draw_circle(pos.x, pos.y, rad + 1.1, with_alpha(AQUA, 0.22));
            draw_circle(pos.x, pos.y, rad, INK);
            draw_circle_lines(pos.x, pos.y, rad - 0.3, 0.85, AQUA);
            let num = format!("{}", idx + 1);
            let sc = if num.len() > 1 { 0.52 } else { 0.66 };
            let nw = width(&num, sc);
            let nh = crate::pixel_text::height(&num, sc);
            label(
                &num,
                pos.x - nw * 0.5,
                pos.y - nh * 0.5,
                sc,
                GOLD,
            );
        }
        if self.rules.play_mode == PlayMode::Legacy {
            let team_colored = self.rules.play_mode == PlayMode::ControlPoint
                || self.rules.team_preset != TeamPreset::Solo;
            for (i, slot) in self.slots.iter().enumerate() {
                if slot.role == Role::Empty {
                    continue;
                }
                let pos = screen(&self.board, center(slot.tile));
                let color = if team_colored {
                    team_color(self.rules.teams[i])
                } else {
                    ACCENTS[i]
                };
                draw_rectangle(pos.x - 5.5, pos.y - 5.5, 11., 11., INK);
                if i == self.selected {
                    draw_rectangle_lines(pos.x - 6.5, pos.y - 6.5, 13., 13., 1.1, color);
                }
                let id_scale = if IDS[i].len() > 1 { 0.80 } else { 0.95 };
                let id_w = width(IDS[i], id_scale);
                label(
                    IDS[i],
                    (pos.x - id_w * 0.5).round(),
                    pos.y - 3.5,
                    id_scale,
                    color,
                );
                if slot.role == Role::Human {
                    draw_rectangle(pos.x - 4., pos.y + 4., 8., 1.5, color);
                }
            }
        }
    }
}

#[cfg(test)]
mod online_editor_tests {
    use super::*;

    #[test]
    fn server_authoritative_editor_preserves_control_rules_and_fog() {
        let mut editor = Editor::new_online();
        let mut setup = editor.setup();
        setup.fog_of_war = false;
        setup.rules.play_mode = PlayMode::ControlPoint;
        setup.rules.zone_count = 2;
        editor.load_setup(setup);
        let edited = editor.setup();
        assert_eq!(edited.rules.play_mode, PlayMode::ControlPoint);
        assert_eq!(edited.rules.zone_count, 2);
        assert!(!edited.fog_of_war);
    }
}

fn part_button(i: usize) -> Rect {
    Rect::new(
        245. + (i % 5) as f32 * 45.,
        169. + (i / 5) as f32 * 20.,
        44.,
        18.,
    )
}
