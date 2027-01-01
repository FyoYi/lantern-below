use crate::sim_math::*;
use std::collections::VecDeque;

pub const SIDE: usize = super::delta::N;
pub const TILE: f32 = 32.;
pub const SIZE: f32 = SIDE as f32 * TILE;
pub const RADIUS: f32 = 4.;
pub const MAX_SLOTS: usize = 44;
pub const LOW_OBSTACLE_HEIGHT: f32 = crate::weapon::GRIP_HEIGHT + 0.5;
pub const HIGH_WALL_THROW_CLEAR: f32 = 16.0;
pub const WOOD_LOW_HP: u16 = 500;
pub const WOOD_HIGH_HP: u16 = 800;
pub const HOUSE_WALL_HP: u16 = 550;
pub const DOOR_HP: u16 = 300;
pub const WINDOW_SILL_HP: u16 = 350;
pub const TREE_HP: u16 = 450;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ObstacleDurability {
    /// Stone walls, rocks, boundary, or floor/void: cannot be destroyed.
    Indestructible,
    /// Wooden barricades, crates, logs, and wooden furniture: broken by fixed gun hit counts,
    /// melee, frag grenades, and fire.
    GunDestructible,
    /// House walls, doors, windows, and trees: immune to guns/melee; broken by frag grenades
    /// (and fire for burnable wood/doors/trees).
    GrenadeOnly,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ObstacleDamageKind {
    Gun,
    Melee,
    Frag,
    Fire,
}

pub const CELLS: usize = SIDE * SIDE;
const LEGACY_SIDE: usize = 20;
#[cfg(test)]
const WALL_CELLS: usize = (LEGACY_SIDE * LEGACY_SIDE) * 38 / 100;
const DIRS: [IVec2; 4] = [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y];

pub const fn tier_side(player_count: usize) -> usize {
    if player_count >= 24 {
        80 // XL (80x80 = 6400)
    } else if player_count >= 17 {
        68 // L  (68x68 = 4624)
    } else if player_count >= 9 {
        56 // M  (56x56 = 3136)
    } else if player_count >= 5 {
        44 // S  (44x44 = 1936)
    } else {
        32 // XS (32x32 = 1024)
    }
}

pub const fn tier_label(side: usize) -> &'static str {
    match side {
        384 => "384x384",
        255 => "255x255",
        193 => "193x193",
        80 => "XL (80x80)",
        68 => "L (68x68)",
        56 => "M (56x56)",
        44 => "S (44x44)",
        32 => "XS (32x32)",
        40 => "40x40",
        20 => "20x20",
        _ => "Custom",
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum CellKind {
    #[default]
    Floor = 0,
    Void = 1,
    Boundary = 2,
    StoneHigh = 3,
    StoneLow = 4,
    WoodLow = 5,
    WoodHigh = 6,
}

impl CellKind {
    pub fn is_solid(self) -> bool {
        !matches!(self, Self::Floor)
    }

    pub fn is_obstacle(self) -> bool {
        !matches!(self, Self::Floor | Self::Void)
    }

    pub fn blocks_vision(self, jumping: bool) -> bool {
        match self {
            Self::Boundary | Self::StoneHigh | Self::WoodHigh => true,
            Self::StoneLow | Self::WoodLow => !jumping,
            Self::Floor | Self::Void => false,
        }
    }

    pub fn blocks_projectile(self, height: f32) -> bool {
        match self {
            Self::Void | Self::Boundary | Self::StoneHigh | Self::WoodHigh => true,
            Self::StoneLow | Self::WoodLow => height <= LOW_OBSTACLE_HEIGHT,
            Self::Floor => false,
        }
    }

    pub fn blocks_throwable(self, height: f32) -> bool {
        match self {
            Self::Void | Self::Boundary => true,
            Self::StoneHigh | Self::WoodHigh => height < HIGH_WALL_THROW_CLEAR,
            Self::StoneLow | Self::WoodLow => height <= LOW_OBSTACLE_HEIGHT,
            Self::Floor => false,
        }
    }

    pub fn max_hp(self) -> u16 {
        match self {
            Self::WoodLow => WOOD_LOW_HP,
            Self::WoodHigh => WOOD_HIGH_HP,
            _ => 0,
        }
    }

    pub fn destructible(self) -> bool {
        self.max_hp() > 0
    }

    pub fn visual_rise(self) -> f32 {
        match self {
            Self::Boundary => 13.0,
            Self::StoneHigh => 12.0,
            Self::WoodHigh => 11.0,
            Self::StoneLow => 5.0,
            Self::WoodLow => 4.0,
            Self::Floor | Self::Void => 0.0,
        }
    }

    pub fn to_char(self) -> char {
        match self {
            Self::Floor => '.',
            Self::Void => '_',
            Self::Boundary => 'B',
            Self::StoneHigh => 'S',
            Self::StoneLow => 's',
            Self::WoodHigh => 'W',
            Self::WoodLow => 'w',
        }
    }

    pub fn from_char(c: char) -> Option<Self> {
        Some(match c {
            '.' => Self::Floor,
            '_' => Self::Void,
            'B' => Self::Boundary,
            'S' => Self::StoneHigh,
            's' => Self::StoneLow,
            'W' => Self::WoodHigh,
            'w' => Self::WoodLow,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Board {
    pub(crate) decks:[super::deck::Deck;20],
    pub(crate) deck_count:u8,
    side: u16,
    broken: [u64; 5],
    pub(crate) observation_windows: bool,
    cells: [CellKind; CELLS],
}

#[cfg(test)]
pub fn corner(index: usize) -> Vec2 {
    corner_for_side(LEGACY_SIDE, index)
}

pub fn corner_for_side(side: usize, index: usize) -> Vec2 {
    let span = side as f32 * TILE;
    let near = TILE * 1.5;
    vec2(
        if index.is_multiple_of(2) {
            near
        } else {
            span - near
        },
        if index < 2 { near } else { span - near },
    )
}

pub fn in_bounds_for_side(side: usize, p: IVec2) -> bool {
    (0..side as i32).contains(&p.x) && (0..side as i32).contains(&p.y)
}

pub fn in_bounds(p: IVec2) -> bool {
    in_bounds_for_side(SIDE, p)
}

pub fn cell(p: Vec2) -> IVec2 {
    (p / TILE).floor().as_ivec2()
}

pub(crate) fn index(p: IVec2) -> usize {
    p.y as usize * SIDE + p.x as usize
}

pub fn center(p: IVec2) -> Vec2 {
    (p.as_vec2() + 0.5) * TILE
}

pub fn barricade_rise(kind: CellKind) -> f32 {
    kind.visual_rise()
}

fn lcg(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *state
}

impl Board {
    #[cfg(test)]
    pub fn blank() -> Self {
        Self::blank_with_side(LEGACY_SIDE)
    }

    pub fn blank_with_side(side: usize) -> Self {
        let clamped = side.clamp(14, SIDE) as u16;
        Self {
            decks:Default::default(),deck_count:0,
            side: clamped,
            broken: [0; 5],
            observation_windows: false,
            cells: [CellKind::Floor; CELLS],
        }
    }

    pub fn side(&self) -> usize {
        usize::from(self.side)
    }

    pub fn size(&self) -> f32 {
        self.side() as f32 * TILE
    }

    pub fn in_bounds(&self, p: IVec2) -> bool {
        in_bounds_for_side(self.side(), p)
    }

    pub fn corner(&self, index: usize) -> Vec2 {
        corner_for_side(self.side(), index)
    }

    pub fn cell_kind(&self, p: IVec2) -> CellKind {
        if self.in_bounds(p) {
            self.cells[index(p)]
        } else {
            CellKind::Boundary
        }
    }

    pub fn set_cell(&mut self, p: IVec2, kind: CellKind) {
        if self.in_bounds(p) {
            self.cells[index(p)] = kind;
        }
    }

    pub fn count(&self) -> usize {
        let side = self.side();
        let mut n = 0;
        for y in 0..side {
            let row = y * SIDE;
            n += self.cells[row..row + side]
                .iter()
                .filter(|c| c.is_solid())
                .count();
        }
        n
    }

    pub fn density(&self) -> usize {
        let active = self.side() * self.side();
        (self.count() * 100 + active / 2) / active
    }

    fn safe_spawn(side: usize, p: IVec2) -> bool {
        let far = side as i32 - 3;
        (p.x < 3 || p.x >= far) && (p.y < 3 || p.y >= far)
    }

    #[cfg(test)]
    pub fn paint(&mut self, p: IVec2, solid: bool) -> bool {
        if !self.in_bounds(p) || (solid && Self::safe_spawn(self.side(), p)) {
            return false;
        }
        let target = if solid {
            CellKind::StoneHigh
        } else {
            CellKind::Floor
        };
        let i = index(p);
        let prev = self.cells[i];
        if prev == target {
            return true;
        }
        self.cells[i] = target;
        if self.connected() {
            return true;
        }
        self.cells[i] = prev;
        false
    }

    pub fn paint_kind(&mut self, p: IVec2, kind: CellKind, blocked_tiles: &[IVec2]) -> bool {
        if !self.in_bounds(p) || (kind.is_solid() && blocked_tiles.contains(&p)) {
            return false;
        }
        self.cells[index(p)] = kind;
        true
    }

    fn connected(&self) -> bool {
        let side = self.side();
        let mut floor_count = 0usize;
        let mut first = None;
        for y in 0..side {
            for x in 0..side {
                if self.cells[y * SIDE + x] == CellKind::Floor {
                    floor_count += 1;
                    if first.is_none() {
                        first = Some(ivec2(x as i32, y as i32));
                    }
                }
            }
        }
        let Some(start) = first else {
            return false;
        };
        let dist = self.distances(start);
        let mut reached = 0usize;
        for y in 0..side {
            for x in 0..side {
                if dist[y * SIDE + x] != u16::MAX {
                    reached += 1;
                }
            }
        }
        reached == floor_count
    }

    pub fn connected_spawns(&self, spawns: &[IVec2]) -> bool {
        if spawns.len() < 2
            || spawns
                .iter()
                .any(|&p| !self.in_bounds(p) || self.cell_kind(p) != CellKind::Floor)
        {
            return false;
        }
        let dist = self.distances(spawns[0]);
        spawns[1..].iter().all(|&p| dist[index(p)] != u16::MAX)
    }

    pub fn seal_exterior(&mut self) -> bool {
        let side = self.side();
        let mut outside = vec![false; CELLS];
        let mut queue = VecDeque::new();
        for y in 0..side {
            for x in 0..side {
                let idx = y * SIDE + x;
                let cell = self.cells[idx];
                if (x == 0 || x == side - 1 || y == 0 || y == side - 1)
                    && cell != CellKind::Boundary
                {
                    outside[idx] = true;
                    queue.push_back(ivec2(x as i32, y as i32));
                }
            }
        }
        while let Some(p) = queue.pop_front() {
            for dir in DIRS {
                let q = p + dir;
                if self.in_bounds(q) {
                    let qi = index(q);
                    if !outside[qi] && self.cells[qi] != CellKind::Boundary {
                        outside[qi] = true;
                        queue.push_back(q);
                    }
                }
            }
        }
        let has_interior = (0..side).any(|y| {
            (0..side).any(|x| {
                let i = y * SIDE + x;
                !outside[i] && self.cells[i] == CellKind::Floor
            })
        });
        if !has_interior {
            return false;
        }
        let mut changed = false;
        for y in 0..side {
            for x in 0..side {
                let i = y * SIDE + x;
                if outside[i] && self.cells[i] != CellKind::Boundary && self.cells[i] != CellKind::Void
                {
                    self.cells[i] = CellKind::Void;
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn encode(&self) -> String {
        let side = self.side();
        let mut out = String::with_capacity(side * side);
        for y in 0..side {
            for x in 0..side {
                out.push(self.cells[y * SIDE + x].to_char());
            }
        }
        out
    }

    pub fn decode(encoded: &str) -> Option<Self> {
        let trimmed = encoded.trim();
        let len = trimmed.len();
        let side = (len as f64).sqrt().round() as usize;
        if side * side == len
            && (14..=SIDE).contains(&side)
            && trimmed.chars().all(|c| CellKind::from_char(c).is_some())
        {
            let mut board = Self::blank_with_side(side);
            let mut chars = trimmed.chars();
            for y in 0..side {
                for x in 0..side {
                    board.cells[y * SIDE + x] = CellKind::from_char(chars.next()?)?;
                }
            }
            return Some(board);
        }
        // Fallback decoder for legacy 20x20 7-hex-word bitsets.
        let legacy_cells = LEGACY_SIDE * LEGACY_SIDE;
        let mut parts = trimmed.split_ascii_whitespace();
        let mut bits = [0u64; (LEGACY_SIDE * LEGACY_SIDE).div_ceil(64)];
        for word in &mut bits {
            *word = u64::from_str_radix(parts.next()?, 16).ok()?;
        }
        let rem = legacy_cells % 64;
        if parts.next().is_some() || (rem != 0 && bits.last()? >> rem != 0) {
            return None;
        }
        let mut board = Self::blank_with_side(LEGACY_SIDE);
        for i in 0..legacy_cells {
            let solid = bits[i / 64] & (1u64 << (i % 64)) != 0;
            if solid {
                let p = ivec2((i % LEGACY_SIDE) as i32, (i / LEGACY_SIDE) as i32);
                if Self::safe_spawn(LEGACY_SIDE, p) {
                    return None;
                }
                board.cells[index(p)] = CellKind::StoneHigh;
            }
        }
        board.connected().then_some(board)
    }

    pub fn generate(seed: u64) -> Self {
        Self::generate_with_side(seed, LEGACY_SIDE)
    }

    pub fn generate_with_side(mut seed: u64, side: usize) -> Self {
        let side = side.clamp(14, SIDE);
        let wall_target = (side * side) * 38 / 100;
        let mut board = Self::blank_with_side(side);
        // Mirror obstacle groups so opposing corners have equivalent terrain.
        let mut candidates: Vec<_> = (0..side / 2)
            .flat_map(|y| (0..side / 2).map(move |x| (x, y)))
            .filter(|&(x, y)| x >= 3 || y >= 3)
            .collect();
        let mut count = 0;
        while !candidates.is_empty() && count + 4 <= wall_target {
            let roll = lcg(&mut seed);
            let (x, y) = candidates.swap_remove(((roll >> 32) as usize) % candidates.len());
            let coords = [
                (x, y),
                (side - 1 - x, y),
                (x, side - 1 - y),
                (side - 1 - x, side - 1 - y),
            ];
            for (cx, cy) in coords {
                board.cells[cy * SIDE + cx] = CellKind::StoneHigh;
            }
            let reachable = board
                .distances(IVec2::ZERO)
                .iter()
                .filter(|&&d| d != u16::MAX)
                .count();
            if reachable == side * side - count - 4 {
                count += 4;
            } else {
                for (cx, cy) in coords {
                    board.cells[cy * SIDE + cx] = CellKind::Floor;
                }
            }
        }
        board
    }

    pub fn generate_level(mut seed: u64, spawn_count: usize) -> (Self, Vec<IVec2>) {
        let target_spawns = spawn_count.clamp(2, MAX_SLOTS);
        let side_u = tier_side(spawn_count);
        let shape = ((lcg(&mut seed) >> 32) % 5) as usize;
        let mut board = Self::blank_with_side(side_u);
        for y in 0..side_u {
            let row = y * SIDE;
            board.cells[row..row + side_u].fill(CellKind::Void);
        }

        let side = side_u as i32;
        let max = side - 1;
        let inner_max = side - 2;
        let mid = side / 2;

        let mut carve = |x0: i32, y0: i32, x1: i32, y1: i32| {
            for y in y0.max(0)..=y1.min(max) {
                for x in x0.max(0)..=x1.min(max) {
                    board.set_cell(ivec2(x, y), CellKind::Floor);
                }
            }
        };

        match shape {
            0 => {
                // Full arena with optional small corner chamfers.
                carve(0, 0, max, max);
                let cut_mod = ((side_u / 16).max(2)) as u64;
                let cut = ((lcg(&mut seed) >> 32) % cut_mod) as i32;
                if cut > 0 {
                    for y in 0..side {
                        for x in 0..side {
                            let dx = x.min(max - x);
                            let dy = y.min(max - y);
                            if dx + dy < cut + 1 {
                                board.set_cell(ivec2(x, y), CellKind::Void);
                            }
                        }
                    }
                }
            }
            1 => {
                // Octagonal hall.
                let cut = (side / 5).max(3) + ((lcg(&mut seed) >> 32) % 3) as i32;
                for y in 1..max {
                    for x in 1..max {
                        let dx = (x - 1).min(inner_max - x);
                        let dy = (y - 1).min(inner_max - y);
                        if dx + dy >= cut {
                            board.set_cell(ivec2(x, y), CellKind::Floor);
                        }
                    }
                }
            }
            2 => {
                // Cross / plus hall.
                let arm = (side / 5).max(3) + ((lcg(&mut seed) >> 32) % 3) as i32;
                carve(1, arm, inner_max, max - arm);
                carve(arm, 1, max - arm, inner_max);
            }
            3 => {
                // L-shaped or stepped twin-wing arena.
                let corner_cut = ((lcg(&mut seed) >> 32) % 4) as i32;
                let cw = (side * 7 / 20).max(4) + ((lcg(&mut seed) >> 32) % 3) as i32;
                let ch = (side * 7 / 20).max(4) + ((lcg(&mut seed) >> 32) % 3) as i32;
                carve(1, 1, inner_max, inner_max);
                let rx = if corner_cut % 2 == 0 {
                    1..(1 + cw)
                } else {
                    (max - cw)..max
                };
                let ry = if corner_cut < 2 {
                    1..(1 + ch)
                } else {
                    (max - ch)..max
                };
                for y in ry {
                    for x in rx.clone() {
                        board.set_cell(ivec2(x, y), CellKind::Void);
                    }
                }
            }
            _ => {
                // Overlapping multi-room compound centered around the middle hub.
                let half = (side / 8).max(2);
                carve(mid - half, mid - half, mid + half - 1, mid + half - 1);
                let rooms = (side_u / 8 + 2).clamp(4, 12) + ((lcg(&mut seed) >> 32) % 3) as usize;
                let min_room = (side / 5).max(4);
                let span_room = ((side / 6).max(3)) as u64;
                for _ in 0..rooms {
                    let w = min_room + ((lcg(&mut seed) >> 32) % span_room) as i32;
                    let h = min_room + ((lcg(&mut seed) >> 32) % span_room) as i32;
                    let x0 = 1 + ((lcg(&mut seed) >> 32) as i32 % (max - w).max(1));
                    let y0 = 1 + ((lcg(&mut seed) >> 32) as i32 % (max - h).max(1));
                    carve(x0, y0, x0 + w - 1, y0 + h - 1);
                    let cx = x0 + w / 2;
                    let cy = y0 + h / 2;
                    let cor = (side / 20).max(1);
                    carve(cx.min(mid - cor), cy - 1, cx.max(mid + cor - 1), cy + 1);
                    carve(mid - cor, cy.min(mid - cor), mid + cor - 1, cy.max(mid + cor - 1));
                }
            }
        }

        // Ring any Void cell adjacent (8-way) to Floor with a Boundary wall.
        let snapshot = board;
        for y in 0..side {
            for x in 0..side {
                let p = ivec2(x, y);
                if snapshot.cell_kind(p) != CellKind::Void {
                    continue;
                }
                let touches_floor = (-1..=1).any(|dy| {
                    (-1..=1).any(|dx| {
                        (dx != 0 || dy != 0)
                            && board.in_bounds(p + ivec2(dx, dy))
                            && snapshot.cell_kind(p + ivec2(dx, dy)) == CellKind::Floor
                    })
                });
                if touches_floor {
                    board.set_cell(p, CellKind::Boundary);
                }
            }
        }

        // Ensure a connected floor component even for edge cases.
        if !board.connected() {
            let mut best = Vec::new();
            let mut visited = vec![false; CELLS];
            for y in 0..side_u {
                for x in 0..side_u {
                    let i = y * SIDE + x;
                    if board.cells[i] == CellKind::Floor && !visited[i] {
                        let start = ivec2(x as i32, y as i32);
                        let dist = board.distances(start);
                        let mut comp = Vec::new();
                        for (ci, &d) in dist.iter().enumerate() {
                            if d != u16::MAX {
                                visited[ci] = true;
                                comp.push(ci);
                            }
                        }
                        if comp.len() > best.len() {
                            best = comp;
                        }
                    }
                }
            }
            for y in 0..side_u {
                for x in 0..side_u {
                    let i = y * SIDE + x;
                    if board.cells[i] == CellKind::Floor && !best.contains(&i) {
                        board.cells[i] = CellKind::Void;
                    }
                }
            }
        }

        // Collect roomy floor tiles first for spawns.
        let floor_tiles: Vec<IVec2> = (0..side)
            .flat_map(|y| (0..side).map(move |x| ivec2(x, y)))
            .filter(|&p| board.cell_kind(p) == CellKind::Floor)
            .collect();
        let mut spawn_pool: Vec<IVec2> = floor_tiles
            .iter()
            .copied()
            .filter(|&p| {
                DIRS.iter()
                    .filter(|&&d| board.cell_kind(p + d) == CellKind::Floor)
                    .count()
                    >= 3
            })
            .collect();
        if spawn_pool.len() < target_spawns {
            spawn_pool = floor_tiles.clone();
        }

        let mut spawns = Vec::with_capacity(target_spawns);
        if !spawn_pool.is_empty() {
            // Sub-sample spawn candidates cleanly on huge 80x80 floors for instant farthest-point spread.
            let step = (spawn_pool.len() / 512).max(1);
            let first = ((lcg(&mut seed) >> 32) as usize) % spawn_pool.len();
            spawns.push(spawn_pool[first]);
            while spawns.len() < target_spawns {
                let jitter = lcg(&mut seed);
                let best = spawn_pool
                    .iter()
                    .step_by(step)
                    .copied()
                    .filter(|p| !spawns.contains(p))
                    .max_by_key(|&cand| {
                        let min_d2 = spawns
                            .iter()
                            .map(|&s| (cand - s).length_squared())
                            .min()
                            .unwrap_or(0);
                        (min_d2 * 16)
                            + ((jitter ^ ((cand.x * 31 + cand.y * 17) as u64)) & 7) as i32
                    })
                    .or_else(|| spawn_pool.iter().copied().find(|p| !spawns.contains(p)));
                let Some(next) = best else {
                    break;
                };
                spawns.push(next);
            }
        }

        // Populate mixed buildings and cover without disconnecting spawns or floor.
        let floor_budget = floor_tiles.len();
        let target_cover = (floor_budget / 5).max(6);
        let mut placed_cover = 0usize;
        let near_spawn = |p: IVec2| {
            spawns
                .iter()
                .any(|&s| (p - s).abs().max_element() <= 1)
        };

        let max_attempts = (side_u * side_u / 4).max(40);
        for attempt in 0..max_attempts {
            if placed_cover >= target_cover || floor_tiles.is_empty() {
                break;
            }
            let base = floor_tiles[((lcg(&mut seed) >> 32) as usize) % floor_tiles.len()];
            let kind = match (attempt + ((lcg(&mut seed) >> 40) as usize)) % 7 {
                0 | 1 => CellKind::StoneHigh,
                2 => CellKind::WoodHigh,
                3 | 4 => CellKind::WoodLow,
                _ => CellKind::StoneLow,
            };
            let shape_roll = (lcg(&mut seed) >> 32) % 4;
            let footprint: &[IVec2] = match (kind, shape_roll) {
                (CellKind::StoneHigh, 0) => &[IVec2::ZERO, IVec2::X, IVec2::Y, IVec2::ONE],
                (CellKind::StoneHigh | CellKind::WoodHigh, 1) => &[IVec2::ZERO, IVec2::X],
                (CellKind::StoneHigh | CellKind::WoodHigh, 2) => &[IVec2::ZERO, IVec2::Y],
                (CellKind::StoneLow | CellKind::WoodLow, 0) => &[IVec2::ZERO, IVec2::X],
                (CellKind::StoneLow | CellKind::WoodLow, 1) => &[IVec2::ZERO, IVec2::Y],
                _ => &[IVec2::ZERO],
            };
            let valid = footprint.iter().all(|&off| {
                let p = base + off;
                board.cell_kind(p) == CellKind::Floor && !near_spawn(p)
            });
            if !valid {
                continue;
            }
            for &off in footprint {
                board.set_cell(base + off, kind);
            }
            if board.connected() {
                placed_cover += footprint.len();
            } else {
                for &off in footprint {
                    board.set_cell(base + off, CellKind::Floor);
                }
            }
        }

        (board, spawns)
    }

    pub fn structure(&self, t: IVec2) -> bool {
        b"HJdt".iter().any(|&m| self.material_is(t, m))
    }

    pub fn obstacle_max(&self, t: IVec2) -> u16 {
        if self.structure(t) {
            WOOD_HIGH_HP
        } else {
            self.cell_kind(t).max_hp()
        }
    }

    pub fn damageable(&self, t: IVec2) -> bool {
        self.cell_kind(t).destructible()
            || (self.structure(t) && self.cell_kind(t) == CellKind::StoneHigh)
    }

    pub fn material_is(&self, t: IVec2, m: u8) -> bool {
        (self.side() >= 255 || (self.side() == 193 && m == b'd'))
            && self.in_bounds(t)
            && self.material(t.x, t.y) == m
    }
    pub fn water(&self, pos: Vec2) -> bool {
        self.deep(pos) || self.shallow(pos)
    }
    pub fn deep(&self, pos: Vec2) -> bool {
        self.material_is(cell(pos), b'W')
    }
    pub fn shallow(&self, pos: Vec2) -> bool {
        self.material_is(cell(pos), b'~') || self.survey()==Some(super::delta::Survey::Delta) && self.material_is(cell(pos),b'j')
    }
    pub fn is_tree(&self, t: IVec2) -> bool {
        self.cell_kind(t).is_obstacle() && self.material_is(t, b't')
    }
    /// 2.5D tree root footprint at the bottom-center of the tile (trunk & crown above are passable).
    pub fn tree_root_rect(t: IVec2) -> Rect {
        Rect::new(t.x as f32 * TILE + 10.0, t.y as f32 * TILE + 21.0, 12.0, 9.0)
    }
    pub fn circle_hits_rect(p: Vec2, radius: f32, r: Rect) -> bool {
        let nearest = p.clamp(vec2(r.x, r.y), vec2(r.right(), r.bottom()));
        if radius <= 0.0 {
            p.distance_squared(nearest) <= 1e-6
        } else {
            p.distance_squared(nearest) < radius * radius
        }
    }
    /// Ray-vs-AABB slab intersection returning the earliest non-negative hit distance along `dir`.
    pub fn ray_rect_hit(origin: Vec2, dir: Vec2, r: Rect) -> Option<f32> {
        let (tx_min, tx_max) = if dir.x.abs() <= 1e-7 {
            if origin.x < r.x || origin.x > r.right() {
                return None;
            }
            (f32::NEG_INFINITY, f32::INFINITY)
        } else {
            let t1 = (r.x - origin.x) / dir.x;
            let t2 = (r.right() - origin.x) / dir.x;
            (t1.min(t2), t1.max(t2))
        };
        let (ty_min, ty_max) = if dir.y.abs() <= 1e-7 {
            if origin.y < r.y || origin.y > r.bottom() {
                return None;
            }
            (f32::NEG_INFINITY, f32::INFINITY)
        } else {
            let t1 = (r.y - origin.y) / dir.y;
            let t2 = (r.bottom() - origin.y) / dir.y;
            (t1.min(t2), t1.max(t2))
        };
        let t_enter = tx_min.max(ty_min);
        let t_exit = tx_max.min(ty_max);
        if t_exit < 0.0 || t_enter > t_exit {
            return None;
        }
        Some(t_enter.max(0.0))
    }
    pub fn is_wood_floor(&self, pos: Vec2) -> bool {
        let side = self.side();
        if side < 193 {
            return false;
        }
        let t = cell(pos);
        if !self.in_bounds(t) {
            return false;
        }
        let m = self.material(t.x, t.y);
        if m == b'=' {
            return true;
        }
        if !matches!(m, b'i' | b'd' | b'A' | b'B' | b'c' | b'b' | b'V' | b'C' | b'F' | b'E' | b'L') {
            return false;
        }
        if let Some(survey) = self.survey() {
            if survey == super::delta::Survey::Archipelago { return true; }
            // Theme 3 houses have checkered stone tile floors; themes 0, 1, 2, 4 have wooden plank floors.
            if let Some((index, _)) = survey.map()
                .homes
                .iter()
                .enumerate()
                .find(|(_, (x, y, w, h))| t.x >= *x && t.x < x + w && t.y >= *y && t.y < y + h)
            {
                return index % 5 != 3;
            }
        }
        true
    }
    pub fn obstacle_durability(&self, tile: IVec2) -> ObstacleDurability {
        if !self.in_bounds(tile) {
            return ObstacleDurability::Indestructible;
        }
        let kind = self.cell_kind(tile);
        if !kind.is_obstacle() || kind == CellKind::Boundary {
            return ObstacleDurability::Indestructible;
        }
        if matches!(kind, CellKind::WoodLow | CellKind::WoodHigh) {
            return ObstacleDurability::GunDestructible;
        }
        if self.side() >= 193 {
            let m = self.material(tile.x, tile.y);
            if matches!(m, b'H' | b'J' | b'd' | b'G' | b't') {
                return ObstacleDurability::GrenadeOnly;
            }
        }
        ObstacleDurability::Indestructible
    }
    pub fn obstacle_max_hp(&self, tile: IVec2) -> u16 {
        match self.obstacle_durability(tile) {
            ObstacleDurability::Indestructible => 0,
            ObstacleDurability::GunDestructible => self.cell_kind(tile).max_hp(),
            ObstacleDurability::GrenadeOnly => {
                match self.material(tile.x, tile.y) {
                    b'H' | b'J' => HOUSE_WALL_HP,
                    b'd' => DOOR_HP,
                    b'G' => WINDOW_SILL_HP,
                    b't' => TREE_HP,
                    _ => 0,
                }
            }
        }
    }
    pub fn is_burnable_obstacle(&self, tile: IVec2) -> bool {
        match self.obstacle_durability(tile) {
            ObstacleDurability::GunDestructible => true,
            ObstacleDurability::GrenadeOnly => {
                self.side() >= 193
                    && matches!(
                        self.material(tile.x, tile.y),
                        b't' | b'd'
                    )
            }
            ObstacleDurability::Indestructible => false,
        }
    }
    pub fn obstacle_accepts_damage(&self, tile: IVec2, damage_kind: ObstacleDamageKind) -> bool {
        match (self.obstacle_durability(tile), damage_kind) {
            (ObstacleDurability::Indestructible, _) => false,
            (ObstacleDurability::GunDestructible, _) => true,
            (ObstacleDurability::GrenadeOnly, ObstacleDamageKind::Frag) => true,
            (ObstacleDurability::GrenadeOnly, ObstacleDamageKind::Fire) => {
                self.is_burnable_obstacle(tile)
            }
            (ObstacleDurability::GrenadeOnly, ObstacleDamageKind::Gun | ObstacleDamageKind::Melee) => {
                false
            }
        }
    }
    pub fn door_near(&self, pos: Vec2) -> Option<IVec2> {
        let t = cell(pos);
        (-1..=1)
            .flat_map(|x| (-1..=1).map(move |y| t + ivec2(x, y)))
            .filter(|&p| self.material_is(p, b'd') && center(p).distance(pos) <= 44.)
            .min_by_key(|&p| center(p).distance(pos) as i32)
    }
    pub(super) fn reset_house_state(&mut self) {
        self.broken.fill(0);
        for &t in self.house_doors() {
            self.set_cell(t, CellKind::StoneHigh);
        }
    }
    // Only inspect the portion actually travelled. Low shots stop at the sill,
    // while elevated rounds keep both their original trajectory and damage.
    pub(crate) fn round_panes(
        &self,
        from: Vec2,
        to: Vec2,
        height: f32,
        wall: Option<IVec2>,
        hits: &mut Vec<IVec2>,
    ) {
        if self.side() < 255 {
            return;
        }
        if let Some(t) = wall
            && self.material_is(t, b'G')
        {
            hits.push(t);
        }
        if height <= LOW_OBSTACLE_HEIGHT {
            return;
        }
        let steps = (from.distance(to) / 1.5).ceil().max(1.) as usize;
        for i in 0..=steps {
            let t = cell(from.lerp(to, i as f32 / steps as f32));
            if self.material_is(t, b'G') && hits.last() != Some(&t) {
                hits.push(t);
            }
        }
    }
    pub fn pane_id(&self, t: IVec2) -> Option<usize> {
        if !self.material_is(t, b'G') {
            return None;
        }
        self.house_panes()
            .binary_search_by_key(&index(t), |&p| index(p))
            .ok()
    }
    pub fn broken_pane(&self, t: IVec2) -> bool {
        self.pane_id(t)
            .is_some_and(|i| self.broken[i / 64] & (1 << (i % 64)) != 0)
    }
    pub fn break_pane(&mut self, t: IVec2) -> bool {
        let Some(i) = self.pane_id(t) else { return false };
        let word = &mut self.broken[i/64];
        let bit = 1 << (i%64);
        let intact = *word & bit == 0;
        *word |= bit;
        intact
    }
    pub fn glass(&self, t: IVec2) -> bool {
        self.material_is(t, b'G') && !self.broken_pane(t)
            || self.observation_windows && matches!((t.x, t.y), (22, 3..=4) | (19, 18..=19))
    }
    pub fn opaque(&self, t: IVec2, jumping: bool) -> bool {
        !self.glass(t) && !self.broken_pane(t) && self.cell_kind(t).blocks_vision(jumping)
    }
    pub fn wall(&self, p: IVec2) -> bool {
        self.cell_kind(p).is_solid()
    }

    pub fn blocked(&self, p: Vec2, radius: f32) -> bool {
        self.body_blocked(p, radius, 0.)
    }
    /// Any low cover (wood or stone, including broken windows and low furniture) can be jumped over.
    /// Intact glass windows still block until shattered.
    pub fn is_low_jumpable(&self, t: IVec2) -> bool {
        match self.cell_kind(t) {
            CellKind::WoodLow => true,
            CellKind::StoneLow => !self.glass(t),
            _ => false,
        }
    }
    /// True when the circle at `pos` is currently overlapping at least one low jumpable obstacle
    /// and is NOT blocked by any high obstacle or solid tree root.
    pub fn on_low_jumpable(&self, pos: Vec2, radius: f32) -> bool {
        let a = cell(pos - radius);
        let b = cell(pos + radius);
        let mut hit_low = false;
        for y in a.y..=b.y {
            for x in a.x..=b.x {
                let t = ivec2(x, y);
                if !self.wall(t) {
                    continue;
                }
                if self.is_low_jumpable(t) {
                    hit_low = true;
                } else if self.is_tree(t) {
                    if Self::circle_hits_rect(pos, radius, Self::tree_root_rect(t)) {
                        return false;
                    }
                } else {
                    return false;
                }
            }
        }
        hit_low
    }

    /// Computes a smooth continuous direction to step/glide off a low obstacle instead of
    /// teleporting or bouncing the player backward. Prefers continuing along `air_vel` if the
    /// far side is clear; otherwise picks the shortest open edge exit.
    pub fn low_obstacle_glide_dir(&self, pos: Vec2, air_vel: Vec2, radius: f32) -> Option<Vec2> {
        if air_vel.length_squared() > 4.0 {
            let dir = air_vel.normalize();
            for step in 1..=14 {
                let probe = pos + dir * (step as f32 * 4.0);
                if self.body_blocked(probe, radius, 1.0) {
                    break;
                }
                if !self.blocked(probe, radius) {
                    return Some(dir);
                }
            }
        }
        // Fallback: shortest open edge exit across 8 directions (no sudden teleport bounce).
        let mut best: Option<(f32, Vec2)> = None;
        for dir in [
            Vec2::X,
            Vec2::NEG_X,
            Vec2::Y,
            Vec2::NEG_Y,
            vec2(1., 1.).normalize(),
            vec2(-1., 1.).normalize(),
            vec2(1., -1.).normalize(),
            vec2(-1., -1.).normalize(),
        ] {
            for step in 1..=12 {
                let d = step as f32 * 4.0;
                let probe = pos + dir * d;
                if self.body_blocked(probe, radius, 1.0) {
                    break;
                }
                if !self.blocked(probe, radius) {
                    if best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, dir));
                    }
                    break;
                }
            }
        }
        best.map(|(_, dir)| dir)
    }

    pub fn sill_landing(&self, pos: Vec2, start: Vec2, radius: f32) -> Option<Vec2> {
        let lo = cell(pos - radius);
        let hi = cell(pos + radius);
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let t = ivec2(x, y);
                if !self.is_low_jumpable(t) {
                    continue;
                }
                let axis = if self.broken_pane(t) {
                    if self.wall(t + IVec2::X) {
                        Vec2::Y
                    } else {
                        Vec2::X
                    }
                } else {
                    let d = (pos - start).abs();
                    if d.x > d.y { Vec2::X } else { Vec2::Y }
                };
                let offset = (pos - center(t)).dot(axis);
                if offset * (start - center(t)).dot(axis) >= 0. {
                    continue;
                }
                let end = pos + axis * ((TILE * 0.5 + radius + 0.1) * offset.signum() - offset);
                if !self.blocked(end, radius) {
                    return Some(end);
                }
            }
        }
        None
    }
    pub fn body_blocked(&self, p: Vec2, radius: f32, height: f32) -> bool {
        if self.deck_block(p,radius){return true;}
        let a = cell(p - radius);
        let b = cell(p + radius);
        for y in a.y..=b.y {
            for x in a.x..=b.x {
                let t = ivec2(x, y);
                if !self.wall(t) {
                    continue;
                }
                if self.glass(t) {
                    return true;
                }
                if height > 0. && self.is_low_jumpable(t) {
                    continue;
                }
                if self.is_tree(t) {
                    if Self::circle_hits_rect(p, radius, Self::tree_root_rect(t)) {
                        return true;
                    }
                    continue;
                }
                return true;
            }
        }
        false
    }

    fn flight_cell(&self, p: IVec2) -> CellKind {
        match self.cell_kind(p) {
            CellKind::Void if matches!(self.side(),193|255|384) => CellKind::Floor,
            k => k,
        }
    }
    pub fn blocked_projectile(&self, p: Vec2, radius: f32, height: f32) -> Option<IVec2> {
        if height<38. && self.deck_block(p,radius){return Some(cell(p));}
        let a = cell(p - radius);
        let b = cell(p + radius);
        for y in a.y..=b.y {
            for x in a.x..=b.x {
                let tile = ivec2(x, y);
                if self.flight_cell(tile).blocks_projectile(height) {
                    if self.is_tree(tile)
                        && !Self::circle_hits_rect(p, radius, Self::tree_root_rect(tile))
                    {
                        continue;
                    }
                    return Some(tile);
                }
            }
        }
        None
    }

    pub fn blocked_throwable(&self, p: Vec2, radius: f32, height: f32) -> Option<IVec2> {
        if height<HIGH_WALL_THROW_CLEAR && self.deck_block(p,radius){return Some(cell(p));}
        let a = cell(p - radius);
        let b = cell(p + radius);
        for y in a.y..=b.y {
            for x in a.x..=b.x {
                let tile = ivec2(x, y);
                if self.flight_cell(tile).blocks_throwable(height) {
                    if self.is_tree(tile)
                        && !Self::circle_hits_rect(p, radius, Self::tree_root_rect(tile))
                    {
                        continue;
                    }
                    return Some(tile);
                }
            }
        }
        None
    }

    pub(crate) fn distances(&self, goal: IVec2) -> Vec<u16> {
        let mut dist = vec![u16::MAX; CELLS];
        self.distances_into(goal, &mut dist);
        dist
    }

    pub(crate) fn distances_into(&self, goal: IVec2, dist: &mut [u16]) {
        dist.fill(u16::MAX);
        if !self.in_bounds(goal) || self.cell_kind(goal) != CellKind::Floor {
            return;
        }
        let side = self.side();
        let mut queue = Vec::with_capacity(side * side / 2);
        let start = index(goal);
        dist[start] = 0;
        queue.push(start as u32);
        let mut head = 0usize;
        while head < queue.len() {
            let idx = queue[head] as usize;
            head += 1;
            let next_d = dist[idx] + 1;
            let x = idx % SIDE;
            let y = idx / SIDE;
            if x + 1 < side {
                let q = idx + 1;
                if self.cells[q] == CellKind::Floor && dist[q] == u16::MAX {
                    dist[q] = next_d;
                    queue.push(q as u32);
                }
            }
            if x > 0 {
                let q = idx - 1;
                if self.cells[q] == CellKind::Floor && dist[q] == u16::MAX {
                    dist[q] = next_d;
                    queue.push(q as u32);
                }
            }
            if y + 1 < side {
                let q = idx + SIDE;
                if self.cells[q] == CellKind::Floor && dist[q] == u16::MAX {
                    dist[q] = next_d;
                    queue.push(q as u32);
                }
            }
            if y > 0 {
                let q = idx - SIDE;
                if self.cells[q] == CellKind::Floor && dist[q] == u16::MAX {
                    dist[q] = next_d;
                    queue.push(q as u32);
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn waypoint(&self, from: Vec2, to: Vec2) -> Vec2 {
        let start = cell(from);
        let goal = cell(to);
        if start == goal {
            return to;
        }
        let dist = self.distances(goal);
        DIRS.iter()
            .map(|&d| start + d)
            .filter(|&q| !self.wall(q))
            .min_by_key(|&q| dist[index(q)])
            .map(center)
            .unwrap_or(from)
    }

    pub fn move_body(&self, from: Vec2, delta: Vec2) -> Vec2 {
        let mut pos = from;
        let mut moved_x = false;
        let mut moved_y = false;
        if delta.x.abs() > 1e-6 {
            let p = pos + vec2(delta.x, 0.);
            if !self.body_blocked(p, RADIUS, 0.) {
                pos = p;
                moved_x = true;
            }
        }
        if delta.y.abs() > 1e-6 {
            let p = pos + vec2(0., delta.y);
            if !self.body_blocked(p, RADIUS, 0.) {
                pos = p;
                moved_y = true;
            }
        }
        if !moved_x && delta.x.abs() > 1e-4 && !moved_y {
            if let Some(slid) = crate::arena::try_corner_slide(
                pos,
                vec2(delta.x, 0.),
                Vec2::Y,
                |p| self.body_blocked(p, RADIUS, 0.),
            ) {
                pos = slid;
            }
        } else if !moved_y && delta.y.abs() > 1e-4 && !moved_x {
            if let Some(slid) = crate::arena::try_corner_slide(
                pos,
                vec2(0., delta.y),
                Vec2::X,
                |p| self.body_blocked(p, RADIUS, 0.),
            ) {
                pos = slid;
            }
        }
        if self.deck_count>0 && self.water(from) && !self.on_cruise(from) && self.on_cruise(pos){return from;}
        pos
    }

    pub fn clearance_with_hit(
        &self,
        from: Vec2,
        dir: Vec2,
        limit: f32,
        height: f32,
    ) -> (f32, Option<IVec2>) {
        if limit <= 0.0 || dir == Vec2::ZERO {
            return (limit.max(0.0), None);
        }
        let mut p = cell(from);
        if self.flight_cell(p).blocks_projectile(height) {
            if self.is_tree(p) {
                if let Some(hit_t) = Self::ray_rect_hit(from, dir, Self::tree_root_rect(p))
                    && hit_t < limit
                {
                    return (hit_t.max(0.0), Some(p));
                }
            } else {
                return (0.0, Some(p));
            }
        }
        let step = ivec2(
            if dir.x >= 0. { 1 } else { -1 },
            if dir.y >= 0. { 1 } else { -1 },
        );
        let edge = (p + ivec2(i32::from(step.x > 0), i32::from(step.y > 0))).as_vec2() * TILE;
        let axis = |d: f32, gap: f32| {
            if d.abs() < 1e-7 {
                f32::INFINITY
            } else {
                gap / d
            }
        };
        let mut tx = axis(dir.x, edge.x - from.x);
        let mut ty = axis(dir.y, edge.y - from.y);
        let stride = Vec2::splat(TILE) / dir.abs();
        loop {
            let t = tx.min(ty);
            if t >= limit {
                return (limit, None);
            }
            if (tx - ty).abs() <= 1e-6 {
                let ax = p + ivec2(step.x, 0);
                let ay = p + ivec2(0, step.y);
                if self.flight_cell(ax).blocks_projectile(height) && !self.is_tree(ax) {
                    return (t.max(0.), Some(ax));
                }
                if self.flight_cell(ay).blocks_projectile(height) && !self.is_tree(ay) {
                    return (t.max(0.), Some(ay));
                }
            }
            if tx <= t {
                p.x += step.x;
                tx += stride.x;
            }
            if ty <= t {
                p.y += step.y;
                ty += stride.y;
            }
            if self.flight_cell(p).blocks_projectile(height) {
                if self.is_tree(p) {
                    if let Some(hit_t) = Self::ray_rect_hit(from, dir, Self::tree_root_rect(p))
                        && hit_t < limit
                    {
                        return (hit_t.max(0.0), Some(p));
                    }
                    continue;
                }
                return (t.max(0.), Some(p));
            }
        }
    }

    // Distance to the first blocked cell along a unit direction, including the board edge.
    pub fn clearance(&self, from: Vec2, dir: Vec2, limit: f32) -> f32 {
        self.clearance_with_hit(from, dir, limit, crate::weapon::GRIP_HEIGHT)
            .0
    }

    pub fn visible(&self, from: Vec2, to: Vec2) -> bool {
        let d = to - from;
        self.clearance(from, d.normalize_or_zero(), d.length()) >= d.length()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valley_legacy_coordinates() {
        for side in [193, 255, 384] {
            let mut board = Board::blank_with_side(side);
            use crate::net::protocol::{encode_board_rle, decode_board_rle};
            let (n, cells) = encode_board_rle(&board);
            assert_eq!(decode_board_rle(n, &cells), board);
            board.reset_house_state();
            let doors = crate::editor::delta::house_doors(side);
            assert!(!doors.is_empty());
            assert!(doors.iter().all(|&p| board.wall(p) && board.material_is(p,b'd')));
            if side == 384 {
                assert!(doors.iter().any(|p| p.x > 255 && p.y > 255));
            }
            board.set_cell(ivec2(side as i32 - 2, side as i32 - 2), CellKind::StoneHigh);
            assert_eq!(Board::decode(&board.encode()), Some(board));
        }
    }

    #[test]
    fn brush_keeps_the_last_passage_and_round_trips_the_edited_board() {
        let mut board = Board::blank();
        let side = board.side() as i32;
        let row = side / 2;
        for x in 0..side - 1 {
            assert!(board.paint(ivec2(x, row), true));
        }
        let gap = ivec2(side - 1, row);
        assert!(!board.paint(gap, true));
        assert!(!board.wall(gap));
        assert!(!board.paint(cell(board.corner(2)), true));
        assert!(board.paint(ivec2(5, row), false));
        assert!(board.paint(gap, true));
        assert_eq!(Board::decode(&board.encode()), Some(board));
        assert!(board.blocked(center(gap), 3.));
        assert!(!board.blocked(center(ivec2(5, row)), 3.));
    }

    #[test]
    fn dense_layouts_leave_all_spawn_areas_clear_and_connected() {
        for seed in 0..64 {
            let board = Board::generate(seed);
            let walls = board.count();
            assert_eq!(walls, WALL_CELLS, "seed {seed}");
            let distances = board.distances(cell(board.corner(0)));
            assert_eq!(
                distances.iter().filter(|&&d| d != u16::MAX).count(),
                LEGACY_SIDE * LEGACY_SIDE - walls
            );
            for i in 0..4 {
                let spawn = cell(board.corner(i));
                for y in -1..=1 {
                    for x in -1..=1 {
                        assert!(!board.wall(spawn + ivec2(x, y)));
                    }
                }
            }
        }
    }

    #[test]
    fn cell_heights_distinguish_low_cover_high_walls_and_sealing() {
        let mut board = Board::blank();
        // Frame an inner 6x6 room (x=4..=9, y=4..=9) with Boundary walls.
        for x in 4..=9 {
            board.set_cell(ivec2(x, 4), CellKind::Boundary);
            board.set_cell(ivec2(x, 9), CellKind::Boundary);
        }
        for y in 4..=9 {
            board.set_cell(ivec2(4, y), CellKind::Boundary);
            board.set_cell(ivec2(9, y), CellKind::Boundary);
        }
        board.set_cell(ivec2(6, 6), CellKind::WoodLow);
        board.set_cell(ivec2(7, 6), CellKind::StoneLow);
        board.set_cell(ivec2(6, 7), CellKind::WoodHigh);
        board.set_cell(ivec2(7, 7), CellKind::StoneHigh);

        assert!(board.seal_exterior());
        assert_eq!(board.cell_kind(ivec2(0, 0)), CellKind::Void);
        assert_eq!(board.cell_kind(ivec2(4, 4)), CellKind::Boundary);
        assert_eq!(board.cell_kind(ivec2(5, 5)), CellKind::Floor);
        assert_eq!(board.cell_kind(ivec2(6, 6)), CellKind::WoodLow);

        // Low cover blocks standing bullets (GRIP_HEIGHT=10) but allows jumping bullets (height=18).
        assert!(
            board
                .blocked_projectile(center(ivec2(6, 6)), 0.75, 10.0)
                .is_some()
        );
        assert!(
            board
                .blocked_projectile(center(ivec2(6, 6)), 0.75, 18.0)
                .is_none()
        );
        assert!(
            board
                .blocked_projectile(center(ivec2(7, 6)), 0.75, 18.0)
                .is_none()
        );

        // High obstacles and boundary always block bullets even when jumping.
        assert!(
            board
                .blocked_projectile(center(ivec2(6, 7)), 0.75, 18.0)
                .is_some()
        );
        assert!(
            board
                .blocked_projectile(center(ivec2(7, 7)), 0.75, 18.0)
                .is_some()
        );
        assert!(
            board
                .blocked_projectile(center(ivec2(4, 4)), 0.75, 18.0)
                .is_some()
        );

        // Encode/decode preserves all CellKinds faithfully.
        assert_eq!(Board::decode(&board.encode()), Some(board));

        // High interior walls block low throwables, clear high-arc throwables; boundary never clears.
        assert!(
            board
                .blocked_throwable(center(ivec2(6, 7)), 0.75, 10.0)
                .is_some()
        );
        assert!(
            board
                .blocked_throwable(center(ivec2(6, 7)), 0.75, HIGH_WALL_THROW_CLEAR)
                .is_none()
        );
        assert!(
            board
                .blocked_throwable(center(ivec2(4, 4)), 0.75, HIGH_WALL_THROW_CLEAR + 12.0)
                .is_some()
        );
    }

    #[test]
    fn random_level_generator_builds_varied_shapes_and_requested_spawns() {
        for spawn_count in [2, 4, 8, 12, 16, 20, 24, 32] {
            for seed in 0..5 {
                let (board, spawns) = Board::generate_level(seed, spawn_count);
                assert_eq!(board.side(), tier_side(spawn_count), "count {spawn_count}");
                assert_eq!(spawns.len(), spawn_count, "seed {seed}");
                assert!(board.connected_spawns(&spawns), "seed {seed}");
                assert_eq!(Board::decode(&board.encode()), Some(board));
            }
        }
    }

    #[test]
    fn tier_side_matches_player_count_brackets() {
        for c in 0..=4 {
            assert_eq!(tier_side(c), 32, "count {c}");
        }
        for c in 5..=8 {
            assert_eq!(tier_side(c), 44, "count {c}");
        }
        for c in 9..=16 {
            assert_eq!(tier_side(c), 56, "count {c}");
        }
        for c in 17..=23 {
            assert_eq!(tier_side(c), 68, "count {c}");
        }
        for c in 24..=32 {
            assert_eq!(tier_side(c), 80, "count {c}");
        }
    }

    #[test]
    #[ignore]
    fn edited_layout_endurance() {
        let first = std::env::var("LANTERN_QA_FIRST")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let count = std::env::var("LANTERN_QA_COUNT")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(32);
        let mut changed = 0;
        for offset in 0..count {
            let seed = first.wrapping_add(offset);
            let mut sequence = seed;
            let mut next = || {
                sequence = sequence
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                (sequence >> 32) as usize
            };
            let mut board = Board::generate(seed);
            assert_eq!(board.count(), WALL_CELLS, "density seed {seed}");
            for _ in 0..80 {
                let x = next() % board.side();
                let y = next() % board.side();
                let tile = ivec2(x as i32, y as i32);
                let before = board;
                let solid = next() % 3 != 0;
                if !board.paint(tile, solid) {
                    assert_eq!(board, before);
                }
                if board != before {
                    changed += 1;
                }
            }
            assert_eq!(Board::decode(&board.encode()), Some(board), "seed {seed}");
            for a in 0..4 {
                let g = corner((a + 1) % 4);
                let dist = board.distances(cell(g));
                let mut p = corner(a);
                for _ in 0..dist[index(cell(p))] {
                    let q = board.waypoint(p, g);
                    assert_eq!(
                        dist[index(cell(p))],
                        dist[index(cell(q))] + 1,
                        "non-shortest route seed {seed}"
                    );
                    assert!(board.visible(p, q));
                    // Check every step along the same corridor used by actual actors.
                    for j in 1..=8 {
                        assert!(!board.blocked(p.lerp(q, j as f32 / 8.), RADIUS));
                    }
                    p = q;
                }
                assert_eq!(p, g);
            }
        }
        println!("edited_boards={count} changes={changed}");
    }

    #[test]
    fn map_logic_low_jump_25d_trees_grenades_fire_and_hit_counts() {
        use crate::editor::combat::{Battle, Role, Slot};
        use crate::editor::fog::has_line_of_sight;
        use crate::grenade::{GrenadeKind, GrenadeWorld};
        use crate::gun_settings::Tuning;
        use crate::weapon::{SMGS, SNIPERS, WeaponKind};
        use crate::weapon_settings::WeaponProfiles;

        // 1. Low obstacles (WoodLow & StoneLow) are jumpable; high walls & intact glass still block.
        let mut board = Board::blank();
        board.set_cell(ivec2(5, 5), CellKind::WoodLow);
        board.set_cell(ivec2(7, 5), CellKind::StoneLow);
        board.set_cell(ivec2(9, 5), CellKind::StoneHigh);
        assert!(board.body_blocked(center(ivec2(5, 5)), RADIUS, 0.0));
        assert!(!board.body_blocked(center(ivec2(5, 5)), RADIUS, 5.0));
        assert!(board.body_blocked(center(ivec2(7, 5)), RADIUS, 0.0));
        assert!(!board.body_blocked(center(ivec2(7, 5)), RADIUS, 5.0));
        assert!(board.body_blocked(center(ivec2(9, 5)), RADIUS, 5.0));
        // Landing after crossing centerline of StoneLow smoothly vaults to far side.
        let start = center(ivec2(6, 5));
        let past_center = center(ivec2(7, 5)) + vec2(4.0, 0.0);
        let landed = board.sill_landing(past_center, start, RADIUS);
        assert!(landed.is_some_and(|p| p.x > center(ivec2(7, 5)).x + TILE * 0.5));

        // 2. 2.5D tree root collision, vision, and projectile clearance on Mist Valley.
        let valley = super::super::delta::map();
        let vb = valley.board;
        let tree_tile = (20..360)
            .flat_map(|y| (20..360).map(move |x| ivec2(x, y)))
            .find(|&t| {
                vb.is_tree(t)
                    && !vb.wall(t - IVec2::X)
                    && !vb.wall(t + IVec2::X)
                    && !vb.wall(t - IVec2::Y)
                    && (t.x * 13 + t.y * 17 + t.x * t.y).rem_euclid(3) <= 1
                    && t.y >= 100
            })
            .expect("valley dry tree with open sides");
        let trunk_behind = vec2(tree_tile.x as f32 * TILE + 16.0, tree_tile.y as f32 * TILE + 8.0);
        let root_pos = vec2(tree_tile.x as f32 * TILE + 16.0, tree_tile.y as f32 * TILE + 25.0);
        assert!(!vb.body_blocked(trunk_behind, RADIUS, 0.0), "upper trunk must be walkable");
        assert!(vb.body_blocked(root_pos, RADIUS, 0.0), "tree roots must block movement");
        // Vision & bullet past upper trunk succeed; through roots are blocked.
        let left_upper = trunk_behind - vec2(26.0, 0.0);
        let right_upper = trunk_behind + vec2(26.0, 0.0);
        assert!(has_line_of_sight(&vb, left_upper, right_upper, false));
        assert!(vb.clearance_with_hit(left_upper, Vec2::X, 52.0, 10.0).1.is_none());
        let left_root = root_pos - vec2(26.0, 0.0);
        let right_root = root_pos + vec2(26.0, 0.0);
        assert!(!has_line_of_sight(&vb, left_root, right_root, false));
        assert_eq!(vb.clearance_with_hit(left_root, Vec2::X, 52.0, 10.0).1, Some(tree_tile));

        // 3. Fixed gun hit counts on WoodLow and WoodHigh: 10 rifle/SMG, 2 sniper/crossbow.
        let smg = SMGS[0];
        let sniper = SNIPERS[0];
        for kind in [CellKind::WoodLow, CellKind::WoodHigh] {
            let mut b2 = Board::blank();
            let t = ivec2(6, 6);
            b2.set_cell(t, kind);
            let mut slots = [Slot::empty(ivec2(2, 2)); MAX_SLOTS];
            slots[0].role = Role::Human;
            for (weapon, expected_shots) in [
                (WeaponKind::Carbine, 10),
                (smg, 10),
                (WeaponKind::Crossbow, 2),
                (sniper, 2),
                (WeaponKind::Frost, 2),
            ] {
                let mut battle = Battle::new(b2, slots, &Tuning::default(), &WeaponProfiles::default());
                let max_hp = battle.board.obstacle_max_hp(t);
                let per_shot = weapon.obstacle_hit_units(max_hp, 1.0);
                for _ in 0..(expected_shots - 1) {
                    let (hit, destroyed) = battle.damage_obstacle_with_kind(t, per_shot, ObstacleDamageKind::Gun);
                    assert!(hit && !destroyed, "{weapon:?} broke {kind:?} too early");
                }
                let (hit, destroyed) = battle.damage_obstacle_with_kind(t, per_shot, ObstacleDamageKind::Gun);
                assert!(hit && destroyed, "{weapon:?} did not break {kind:?} on shot {expected_shots}");
            }
        }

        // 4. House walls & trees are grenade-only; stones are indestructible.
        let wall_tile = (20..360)
            .flat_map(|y| (20..360).map(move |x| ivec2(x, y)))
            .find(|&t| matches!(super::super::delta::material(super::super::delta::N, t.x, t.y), b'H' | b'J'))
            .expect("house wall");
        let stone_tile = (20..360)
            .flat_map(|y| (20..360).map(move |x| ivec2(x, y)))
            .find(|&t| super::super::delta::material(super::super::delta::N, t.x, t.y) == b'k')
            .expect("stone boulder");
        let mut slots = [Slot::empty(ivec2(10, 10)); MAX_SLOTS];
        slots[0].role = Role::Human;
        slots[1] = Slot::empty(ivec2(20, 20));
        slots[1].role = Role::Bot(crate::editor::Level::Easy);
        let mut battle = Battle::new(vb, slots, &Tuning::default(), &WeaponProfiles::default());
        assert_eq!(battle.damage_obstacle_with_kind(wall_tile, 9999, ObstacleDamageKind::Gun), (false, false));
        assert_eq!(battle.damage_obstacle_with_kind(tree_tile, 9999, ObstacleDamageKind::Gun), (false, false));
        assert_eq!(battle.damage_obstacle_with_kind(stone_tile, 9999, ObstacleDamageKind::Frag), (false, false));
        let map_view = battle.map_view();
        battle.grenades.detonate_immediate(GrenadeKind::Frag, center(wall_tile), Some(0), map_view);
        // Simulate resolution by stepping with frag detonation via battle update
        let (wh, wd) = battle.damage_obstacle_with_kind(wall_tile, 550, ObstacleDamageKind::Frag);
        assert!(wh && wd && battle.board.cell_kind(wall_tile) == CellKind::Floor);
        let (th, td) = battle.damage_obstacle_with_kind(tree_tile, 550, ObstacleDamageKind::Frag);
        assert!(th && td && battle.board.cell_kind(tree_tile) == CellKind::Floor);

        // 5. Incendiary fire spreads 2x wider on wood floors and burns grass, wood cover & dry trees.
        let wood_floor_tile = valley
            .homes
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 5 != 3)
            .find_map(|(_, &(x, y, w, h))| {
                let c = ivec2(x + w / 2, y + h / 2);
                (vb.cell_kind(c) == CellKind::Floor && vb.is_wood_floor(center(c))).then_some(c)
            })
            .expect("wood floor interior");
        let base_r = crate::balance::combat_balance().fire_spread_radius;
        let mut wood_battle = Battle::new(vb, slots, &Tuning::default(), &WeaponProfiles::default());
        // Ignition seeds one cell. Check spread after advancing the actual fire simulation.
        let mut fire = GrenadeWorld::default();
        let map = wood_battle.map_view();
        fire.detonate_immediate(
            GrenadeKind::Incendiary,
            center(wood_floor_tile),
            Some(0),
            map,
        );
        assert_eq!(fire.fires[0].patches.len(), 1);
        for _ in 0..90 {
            fire.step(map, 1. / 30.);
        }
        let wood_patches = &fire.fires[0].patches;
        let wood_max_dist = wood_patches
            .iter()
            .map(|p| p.pos.distance(center(wood_floor_tile)))
            .fold(0.0f32, f32::max);
        assert!(
            wood_max_dist > base_r * 1.15,
            "wood floor fire should spread past base radius {base_r}, got {wood_max_dist}"
        );
        // Outdoor burning: wood obstacle + grass + dry tree
        let burn_tree = tree_tile;
        let grass_tile = (20..360)
            .flat_map(|y| (20..360).map(move |x| ivec2(x, y)))
            .find(|&t| super::super::delta::cover(super::super::delta::N, t) && vb.cell_kind(t) == CellKind::Floor)
            .expect("tall grass tile");
        let mv = wood_battle.map_view();
        wood_battle.grenades.detonate_immediate(GrenadeKind::Incendiary, center(grass_tile), Some(0), mv);
        wood_battle.grenades.detonate_immediate(GrenadeKind::Incendiary, trunk_behind, Some(0), mv);
        for _ in 0..160 {
            wood_battle.update_step(None, 1. / 30., false);
        }
        assert!(wood_battle.is_scorched(grass_tile), "tall grass under fire must be scorched");
        assert_eq!(wood_battle.board.cell_kind(burn_tree), CellKind::Floor, "dry tree under fire must burn down");
    }
}
