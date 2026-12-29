use super::board::{self, Board, MAX_SLOTS, SIDE, TILE};
use crate::sim_math::*;
use std::f32::consts::PI;

pub const GRID: usize = 160;
pub const HALF_FOV: f32 = PI / 3.0;
pub const COS_HALF_FOV: f32 = 0.5;
const CELLS: usize = GRID * GRID;
const TILES: usize = SIDE * SIDE;
const RAYS: usize = 720;
const SELF_RADIUS: f32 = 10.0;
const LOW_OBSTACLE_THRESHOLD: f32 = 16.0;
const SMOKE_INNER_VISION: f32 = 20.0;

#[derive(Clone, Copy, Debug)]
pub struct SmokeOccluder {
    pub center: Vec2,
    pub radius: f32,
}

pub(crate) fn ray_smoke_distance(eye: Vec2, dir: Vec2, smokes: &[SmokeOccluder]) -> f32 {
    if smokes.is_empty() {
        return f32::INFINITY;
    }
    let mut best = f32::INFINITY;
    for s in smokes {
        let oc = eye - s.center;
        let dist_sq = oc.length_squared();
        let r_sq = s.radius * s.radius;
        if dist_sq < r_sq {
            best = best.min(SMOKE_INNER_VISION);
            continue;
        }
        let b = oc.dot(dir);
        if b >= 0.0 {
            continue;
        }
        let disc = b * b - (dist_sq - r_sq);
        if disc >= 0.0 {
            let t_enter = (-b - disc.sqrt()).max(0.0);
            best = best.min(t_enter + 5.0);
        }
    }
    best
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Unexplored,
    Explored,
    Visible,
}

fn tile_index(tile: IVec2) -> usize {
    tile.y as usize * SIDE + tile.x as usize
}

fn resolution(world_size: f32) -> usize {
    if world_size > 80. * TILE {
        (world_size / TILE) as usize * 2
    } else {
        GRID
    }
}

fn cell_coords(pos: Vec2, world_size: f32) -> Option<(usize, usize)> {
    if !pos.is_finite() || pos.x < 0.0 || pos.y < 0.0 || pos.x > world_size || pos.y > world_size {
        return None;
    }
    let grid = resolution(world_size);
    let cell_step = world_size / grid as f32;
    let gx = (pos.x / cell_step).floor().clamp(0.0, (grid - 1) as f32) as usize;
    let gy = (pos.y / cell_step).floor().clamp(0.0, (grid - 1) as f32) as usize;
    Some((gx, gy))
}

fn cast_ray_with_smoke(
    board: &Board,
    eye: Vec2,
    dir: Vec2,
    jumping: bool,
    smokes: &[SmokeOccluder],
    mut on_wall: impl FnMut(IVec2),
) -> f32 {
    ray_distance_with_smoke(board, eye, dir, jumping, smokes, |cell| {
        if board.cell_kind(cell).is_obstacle() {
            on_wall(cell);
        }
    })
}

pub(crate) fn ray_distance(
    board: &Board,
    eye: Vec2,
    dir: Vec2,
    jumping: bool,
    on_tile: impl FnMut(IVec2),
) -> f32 {
    ray_distance_with_smoke(board, eye, dir, jumping, &[], on_tile)
}

pub(crate) fn ray_distance_with_smoke(
    board: &Board,
    eye: Vec2,
    dir: Vec2,
    jumping: bool,
    smokes: &[SmokeOccluder],
    mut on_tile: impl FnMut(IVec2),
) -> f32 {
    let limit = ray_smoke_distance(eye, dir, smokes).min(board.deck_ray(eye,dir));
    let mut cell = board::cell(eye);
    if board.in_bounds(cell) {
        on_tile(cell);
        if board.is_tree(cell)
            && board.opaque(cell, jumping)
            && let Some(hit_t) = Board::ray_rect_hit(eye, dir, Board::tree_root_rect(cell))
        {
            return hit_t.min(limit);
        }
    }
    let step_x = if dir.x >= 0.0 { 1 } else { -1 };
    let step_y = if dir.y >= 0.0 { 1 } else { -1 };
    let mut tx = if dir.x.abs() <= 1e-6 {
        f32::INFINITY
    } else {
        let edge_x = (cell.x + i32::from(step_x > 0)) as f32 * TILE;
        ((edge_x - eye.x) / dir.x).max(0.0)
    };
    let mut ty = if dir.y.abs() <= 1e-6 {
        f32::INFINITY
    } else {
        let edge_y = (cell.y + i32::from(step_y > 0)) as f32 * TILE;
        ((edge_y - eye.y) / dir.y).max(0.0)
    };
    let dx = if dir.x.abs() <= 1e-6 {
        f32::INFINITY
    } else {
        TILE / dir.x.abs()
    };
    let dy = if dir.y.abs() <= 1e-6 {
        f32::INFINITY
    } else {
        TILE / dir.y.abs()
    };

    let side = board.side();
    for _ in 0..=(side * 4) {
        let t = tx.min(ty);
        if !t.is_finite() {
            return limit.min(0.0);
        }
        if t >= limit {
            return limit;
        }
        if (tx - ty).abs() <= 1e-5 {
            let adj_x = cell + ivec2(step_x, 0);
            let adj_y = cell + ivec2(0, step_y);
            let bx = !board.in_bounds(adj_x)
                || (board.opaque(adj_x, jumping) && !board.is_tree(adj_x));
            let by = !board.in_bounds(adj_y)
                || (board.opaque(adj_y, jumping) && !board.is_tree(adj_y));
            if bx && by {
                if board.in_bounds(adj_x) {
                    on_tile(adj_x);
                }
                if board.in_bounds(adj_y) {
                    on_tile(adj_y);
                }
                return t;
            }
            cell.x += step_x;
            cell.y += step_y;
            tx += dx;
            ty += dy;
        } else if tx < ty {
            cell.x += step_x;
            tx += dx;
        } else {
            cell.y += step_y;
            ty += dy;
        }

        if !board.in_bounds(cell) {
            return t;
        }
        on_tile(cell);
        if board.opaque(cell, jumping) {
            if board.is_tree(cell) {
                if let Some(hit_t) = Board::ray_rect_hit(eye, dir, Board::tree_root_rect(cell)) {
                    return hit_t.min(limit);
                }
                continue;
            }
            return t;
        }
    }
    (board.size() * 2.0).min(limit)
}

pub fn has_line_of_sight(board: &Board, eye: Vec2, target: Vec2, jumping: bool) -> bool {
    has_los_with_smoke(board, eye, target, jumping, &[])
}

pub(crate) fn has_los_with_smoke(
    board: &Board,
    eye: Vec2,
    target: Vec2,
    jumping: bool,
    smokes: &[SmokeOccluder],
) -> bool {
    let delta = target - eye;
    let dist_sq = delta.length_squared();
    if dist_sq <= 1e-6 {
        return true;
    }
    let dist = dist_sq.sqrt();
    let hit = cast_ray_with_smoke(board, eye, delta / dist, jumping, smokes, |_| {});
    dist <= hit + 1e-3
}

#[cfg(test)]
pub fn can_see(board: &Board, eye: Vec2, facing: Vec2, jumping: bool, target: Vec2) -> bool {
    can_see_with_smoke(board, eye, facing, jumping, &[], target)
}

pub fn can_see_with_smoke(
    board: &Board,
    eye: Vec2,
    facing: Vec2,
    jumping: bool,
    smokes: &[SmokeOccluder],
    target: Vec2,
) -> bool {
    let delta = target - eye;
    let dist_sq = delta.length_squared();
    if dist_sq <= 1e-6 {
        return true;
    }
    let forward = facing.normalize_or_zero();
    if forward == Vec2::ZERO {
        return true;
    }
    let dist = dist_sq.sqrt();
    if delta.dot(forward) < dist * COS_HALF_FOV - 1e-4 * dist {
        return false;
    }
    let hit = cast_ray_with_smoke(board, eye, delta / dist, jumping, smokes, |_| {});
    dist <= hit + 1e-3
}

pub struct FogOfWar {
    #[cfg(test)]
    full_scan: bool,
    fog_enabled: bool,
    observer_slot: usize,
    board_side: usize,
    world_size: f32,
    eye: Vec2,
    facing: Vec2,
    jumping: bool,
    smokes: Vec<SmokeOccluder>,
    visible_cells: Vec<bool>,
    visual_visible: Vec<bool>,
    visual_explored: [Vec<bool>; MAX_SLOTS],
    visible_tiles: Vec<bool>,
    explored_tiles: Vec<Vec<bool>>,
}

impl FogOfWar {
    pub fn new(fog_enabled: bool) -> Self {
        Self {
            fog_enabled,
            #[cfg(test)]
            full_scan: false,
            observer_slot: 0,
            board_side: 20,
            world_size: 20.0 * TILE,
            eye: Vec2::ZERO,
            facing: Vec2::X,
            jumping: false,
            smokes: Vec::new(),
            visible_cells: vec![false; CELLS],
            visual_visible: vec![false; CELLS],
            visual_explored: std::array::from_fn(|_| vec![false; CELLS]),
            visible_tiles: vec![false; TILES],
            explored_tiles: vec![vec![false; TILES]; MAX_SLOTS],
        }
    }

    pub fn world_size(&self) -> f32 {
        self.world_size
    }

    pub fn fog_enabled(&self) -> bool {
        self.fog_enabled
    }

    #[cfg(test)]
    pub fn update(&mut self, board: &Board, slot: usize, eye: Vec2, facing: Vec2, jumping: bool) {
        self.update_with_smoke(board, slot, eye, facing, jumping, &[]);
    }

    pub fn update_with_smoke(
        &mut self,
        board: &Board,
        slot: usize,
        eye: Vec2,
        facing: Vec2,
        jumping: bool,
        smokes: &[SmokeOccluder],
    ) {
        let slot = slot.min(MAX_SLOTS - 1);
        let forward = facing.normalize_or_zero();
        let forward = if forward == Vec2::ZERO {
            Vec2::X
        } else {
            forward
        };
        let right = vec2(-forward.y, forward.x);

        self.observer_slot = slot;
        self.board_side = board.side();
        self.world_size = board.size();
        self.eye = eye;
        self.facing = forward;
        self.jumping = jumping;
        self.smokes.clear();
        self.smokes.extend_from_slice(smokes);
        self.visible_cells.fill(false);
        self.visual_visible.fill(false);
        self.visible_tiles.fill(false);

        let mut ray_dist = [0.0f32; RAYS];
        for (k, slot_dist) in ray_dist.iter_mut().enumerate() {
            let angle = -HALF_FOV + (2.0 * HALF_FOV) * (k as f32 + 0.5) / RAYS as f32;
            let dir = forward * angle.cos() + right * angle.sin();
            *slot_dist = cast_ray_with_smoke(board, eye, dir, jumping, smokes, |tile| {
                let idx = tile_index(tile);
                self.visible_tiles[idx] = true;
                self.explored_tiles[slot][idx] = true;
            });
        }

        let side = board.side();
        let grid = self.grid();
        if self.visible_cells.len() != grid * grid {
            self.visible_cells.resize(grid * grid, false);
            self.visual_visible.resize(grid * grid, false);
        }
        // Only observers actually used by this client need a high-resolution history.
        self.visual_explored[slot].resize(grid * grid, false);
        let cell_step = self.world_size / grid as f32;
        let cos_sq = COS_HALF_FOV * COS_HALF_FOV;
        // No sample can be visible beyond the longest ray plus the existing
        // edge tolerance. Keep the original full-grid scan on smaller boards.
        let reach = ray_dist.iter().copied().fold(SELF_RADIUS, f32::max) + 1.5;
        let span = |v: f32| {
            if side <= 80 {
                return 0..grid;
            }
            let lo = ((v - reach) / cell_step).floor() as usize;
            let hi = ((v + reach) / cell_step).ceil() as usize;
            lo.saturating_sub(1)..hi.saturating_add(1).min(grid)
        };
        // Skip empty 8x8 blocks on valley maps. At most half a ray spacing
        // separates a visible sample from its ray. Inflate each step by that
        // arc length plus half a step, then retain the exact cone test below.
        const BLOCK: usize = 8;
        let blocks = grid.div_ceil(BLOCK);
        let mut active = vec![side <= 80; blocks * blocks];
        if side > 80 {
            let stride = BLOCK as f32 * cell_step;
            for (k, &distance) in ray_dist.iter().enumerate() {
                let angle = -HALF_FOV + (2.0 * HALF_FOV) * (k as f32 + 0.5) / RAYS as f32;
                let dir = forward * angle.cos() + right * angle.sin();
                let length = (distance + 1.5).max(SELF_RADIUS);
                let n = (length / stride).ceil() as usize;
                let margin = 0.5 * stride + length * HALF_FOV / RAYS as f32 + 1.;
                for j in 0..=n {
                    let p = eye + dir * (length * j as f32 / n as f32);
                    let range = |v: f32| {
                        ((v - margin) / stride) as usize
                            ..(((v + margin) / stride) as usize + 1).min(blocks)
                    };
                    for y in range(p.y) {
                        for x in range(p.x) {
                            active[y * blocks + x] = true;
                        }
                    }
                }
            }
        }
        #[cfg(test)]
        if self.full_scan {
            active.fill(true);
        }
        let columns = span(eye.x);
        for gy in span(eye.y) {
            let cy = (gy as f32 + 0.5) * cell_step;
            let dy = cy - eye.y;
            let ty = ((cy / TILE).floor() as usize).min(side - 1);
            let row = gy * grid;
            for gx in columns.clone() {
                if !active[gy / BLOCK * blocks + gx / BLOCK] {
                    continue;
                }
                let cx = (gx as f32 + 0.5) * cell_step;
                let tx = ((cx / TILE).floor() as usize).min(side - 1);
                let tile = ivec2(tx as i32, ty as i32);
                let kind = board.cell_kind(tile);
                let dx = cx - eye.x;
                let dist_sq = dx * dx + dy * dy;
                let mut vis = dist_sq <= SELF_RADIUS * SELF_RADIUS && !kind.is_solid();
                if !vis {
                    let fwd = dx * forward.x + dy * forward.y;
                    if fwd > 0.0 && fwd * fwd >= dist_sq * cos_sq {
                        let lat = dx * right.x + dy * right.y;
                        let angle = lat.atan2(fwd);
                        let k = (((angle + HALF_FOV) / (2.0 * HALF_FOV)) * RAYS as f32 - 0.5)
                            .round()
                            .clamp(0.0, (RAYS - 1) as f32) as usize;
                        let reach = ray_dist[k] + 1.5;
                        vis = dist_sq <= reach * reach;
                    }
                }
                if vis {
                    let idx = row + gx;
                    self.visible_cells[idx] = true;
                    self.visual_explored[slot][idx] = true;
                    if !kind.is_solid() {
                        let t_idx = tile_index(tile);
                        self.visible_tiles[t_idx] = true;
                        self.explored_tiles[slot][t_idx] = true;
                    }
                }
            }
        }

        self.visual_visible.copy_from_slice(&self.visible_cells);

        // Reveal the full tile footprint and 2.5D top overhang of any visible wall
        // in the visual fog mask without leaking geometric LOS behind the wall.
        for ty in 0..side as i32 {
            for tx in 0..side as i32 {
                let tile = ivec2(tx, ty);
                let kind = board.cell_kind(tile);
                let t_idx = tile_index(tile);
                if !self.visible_tiles[t_idx] || !kind.is_obstacle() {
                    continue;
                }
                let x0 = ((tx as f32 * TILE / cell_step).floor() as usize).min(grid - 1);
                let x1 = (((tx + 1) as f32 * TILE / cell_step).ceil() as usize).min(grid);
                let base_y0 = ((ty as f32 * TILE / cell_step).floor() as usize).min(grid - 1);
                let base_y1 = (((ty + 1) as f32 * TILE / cell_step).ceil() as usize).min(grid);
                for gy in base_y0..base_y1 {
                    let row = gy * grid;
                    for gx in x0..x1 {
                        self.visible_cells[row + gx] = true;
                    }
                }

                let rise = board::barricade_rise(kind);
                let top_world = (ty as f32 * TILE - rise).max(0.0);
                let vis_y0 = (top_world / cell_step)
                    .floor()
                    .clamp(0.0, (grid - 1) as f32) as usize;
                for gy in vis_y0..base_y1 {
                    let row = gy * grid;
                    for gx in x0..x1 {
                        let idx = row + gx;
                        self.visual_visible[idx] = true;
                        self.visual_explored[slot][idx] = true;
                    }
                }
            }
        }
    }

    pub fn grid(&self) -> usize {
        resolution(self.world_size)
    }
    pub fn smoke_clear(&self, target: Vec2) -> bool {
        let delta = target - self.eye;
        ray_smoke_distance(self.eye, delta.normalize_or_zero(), &self.smokes) >= delta.length()
    }
    pub fn can_see_point(&self, board: &Board, target: Vec2) -> bool {
        can_see_with_smoke(
            board,
            self.eye,
            self.facing,
            self.jumping,
            &self.smokes,
            target,
        )
    }

    pub fn can_see_wall_only(&self, board: &Board, target: Vec2) -> bool {
        !self.fog_enabled
            || can_see_with_smoke(board, self.eye, self.facing, self.jumping, &[], target)
    }

    pub fn is_world_visible(&self, pos: Vec2) -> bool {
        let Some((gx, gy)) = cell_coords(pos, self.world_size) else {
            return false;
        };
        self.visible_cells[gy * self.grid() + gx]
    }

    pub fn is_tile_visible(&self, tile: IVec2) -> bool {
        board::in_bounds_for_side(self.board_side, tile) && self.visible_tiles[tile_index(tile)]
    }

    pub fn tile_state(&self, tile: IVec2) -> Visibility {
        if !board::in_bounds_for_side(self.board_side, tile) {
            return if self.fog_enabled {
                Visibility::Unexplored
            } else {
                Visibility::Explored
            };
        }
        let idx = tile_index(tile);
        if self.visible_tiles[idx] {
            Visibility::Visible
        } else if !self.fog_enabled || self.explored_tiles[self.observer_slot][idx] {
            Visibility::Explored
        } else {
            Visibility::Unexplored
        }
    }

    pub fn cell_state(&self, idx: usize) -> Visibility {
        if self.visual_visible[idx] {
            Visibility::Visible
        } else if !self.fog_enabled || self.visual_explored[self.observer_slot][idx] {
            Visibility::Explored
        } else {
            Visibility::Unexplored
        }
    }
}

const SCENE_CELL: f32 = 4.0;
const SCENE_RAYS: usize = 540;

fn obstacle_ray(
    obstacles: &[crate::arena::Obstacle],
    eye: Vec2,
    dir: Vec2,
    jumping: bool,
) -> (f32, u32) {
    let mut best = 1000.0f32;
    let mut best_idx = None;
    let mut low_mask = 0u32;

    for (idx, ob) in obstacles.iter().enumerate() {
        let min_x = ob.rect.x;
        let max_x = ob.rect.right();
        let min_y = ob.rect.y;
        let max_y = ob.rect.bottom();

        let (tx1, tx2) = if dir.x.abs() <= 1e-6 {
            if eye.x < min_x || eye.x > max_x {
                continue;
            }
            (-f32::INFINITY, f32::INFINITY)
        } else {
            let t1 = (min_x - eye.x) / dir.x;
            let t2 = (max_x - eye.x) / dir.x;
            (t1.min(t2), t1.max(t2))
        };

        let (ty1, ty2) = if dir.y.abs() <= 1e-6 {
            if eye.y < min_y || eye.y > max_y {
                continue;
            }
            (-f32::INFINITY, f32::INFINITY)
        } else {
            let t1 = (min_y - eye.y) / dir.y;
            let t2 = (max_y - eye.y) / dir.y;
            (t1.min(t2), t1.max(t2))
        };

        let t_enter = tx1.max(ty1);
        let t_exit = tx2.min(ty2);
        if t_exit > 1e-4 && t_enter <= t_exit && t_enter > 1e-4 {
            if jumping && ob.height <= LOW_OBSTACLE_THRESHOLD {
                if idx < 32 {
                    low_mask |= 1u32 << idx;
                }
                continue;
            }
            if t_enter < best {
                best = t_enter;
                best_idx = Some(idx);
            }
        }
    }

    let mut hit_mask = 0u32;
    if let Some(idx) = best_idx
        && idx < 32
    {
        hit_mask |= 1u32 << idx;
    }
    // Reveal any low obstacles passed over along the unobstructed segment before `best`.
    for (idx, ob) in obstacles.iter().enumerate() {
        if idx < 32 && low_mask & (1u32 << idx) != 0 {
            let center_dist = (ob.rect.center() - eye).length();
            if center_dist <= best + 32.0 {
                hit_mask |= 1u32 << idx;
            }
        }
    }
    (best, hit_mask)
}

#[cfg(test)]
pub fn can_see_obstacles(
    obstacles: &[crate::arena::Obstacle],
    eye: Vec2,
    facing: Vec2,
    jumping: bool,
    target: Vec2,
) -> bool {
    can_see_obstacles_with_smoke(obstacles, eye, facing, jumping, &[], target)
}

pub fn can_see_obstacles_with_smoke(
    obstacles: &[crate::arena::Obstacle],
    eye: Vec2,
    facing: Vec2,
    jumping: bool,
    smokes: &[SmokeOccluder],
    target: Vec2,
) -> bool {
    let delta = target - eye;
    let dist_sq = delta.length_squared();
    if dist_sq <= 1e-6 {
        return true;
    }
    let forward = facing.normalize_or_zero();
    if forward == Vec2::ZERO {
        return true;
    }
    let dist = dist_sq.sqrt();
    if delta.dot(forward) < dist * COS_HALF_FOV - 1e-4 * dist {
        return false;
    }
    let dir = delta / dist;
    let (hit, _) = obstacle_ray(obstacles, eye, dir, jumping);
    let smoke_cap = ray_smoke_distance(eye, dir, smokes);
    dist <= hit.min(smoke_cap) + 1e-3
}

pub struct SceneVision {
    bounds: Rect,
    grid_w: usize,
    grid_h: usize,
    eye: Vec2,
    facing: Vec2,
    jumping: bool,
    smokes: Vec<SmokeOccluder>,
    visible_cells: Vec<bool>,
    visual_visible: Vec<bool>,
}

impl SceneVision {
    pub fn new(bounds: Rect) -> Self {
        let grid_w = (bounds.w / SCENE_CELL).ceil().max(1.0) as usize;
        let grid_h = (bounds.h / SCENE_CELL).ceil().max(1.0) as usize;
        let count = grid_w * grid_h;
        Self {
            bounds,
            grid_w,
            grid_h,
            eye: Vec2::ZERO,
            facing: Vec2::X,
            jumping: false,
            smokes: Vec::new(),
            visible_cells: vec![false; count],
            visual_visible: vec![false; count],
        }
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn size(&self) -> (usize, usize) {
        (self.grid_w, self.grid_h)
    }

    #[cfg(test)]
    pub fn update(
        &mut self,
        obstacles: &[crate::arena::Obstacle],
        eye: Vec2,
        facing: Vec2,
        jumping: bool,
    ) {
        self.update_with_smoke(obstacles, eye, facing, jumping, &[]);
    }

    pub fn update_with_smoke(
        &mut self,
        obstacles: &[crate::arena::Obstacle],
        eye: Vec2,
        facing: Vec2,
        jumping: bool,
        smokes: &[SmokeOccluder],
    ) {
        let forward = facing.normalize_or_zero();
        let forward = if forward == Vec2::ZERO {
            Vec2::X
        } else {
            forward
        };
        let right = vec2(-forward.y, forward.x);
        self.eye = eye;
        self.facing = forward;
        self.jumping = jumping;
        self.smokes.clear();
        self.smokes.extend_from_slice(smokes);
        self.visible_cells.fill(false);

        let mut ray_dist = [0.0f32; SCENE_RAYS];
        let mut hit_mask = 0u32;
        for (k, slot_dist) in ray_dist.iter_mut().enumerate() {
            let angle = -HALF_FOV + (2.0 * HALF_FOV) * (k as f32 + 0.5) / SCENE_RAYS as f32;
            let dir = forward * angle.cos() + right * angle.sin();
            let (dist, mask) = obstacle_ray(obstacles, eye, dir, jumping);
            let smoke_cap = ray_smoke_distance(eye, dir, smokes);
            *slot_dist = dist.min(smoke_cap);
            if dist <= smoke_cap {
                hit_mask |= mask;
            }
        }

        let cos_sq = COS_HALF_FOV * COS_HALF_FOV;
        for gy in 0..self.grid_h {
            let cy = self.bounds.y + (gy as f32 + 0.5) * SCENE_CELL;
            let dy = cy - eye.y;
            let row = gy * self.grid_w;
            for gx in 0..self.grid_w {
                let cx = self.bounds.x + (gx as f32 + 0.5) * SCENE_CELL;
                let dx = cx - eye.x;
                let dist_sq = dx * dx + dy * dy;
                let in_obstacle = obstacles.iter().any(|ob| ob.rect.contains(vec2(cx, cy)));
                let mut vis = dist_sq <= SELF_RADIUS * SELF_RADIUS && !in_obstacle;
                if !vis {
                    let fwd = dx * forward.x + dy * forward.y;
                    if fwd > 0.0 && fwd * fwd >= dist_sq * cos_sq {
                        let lat = dx * right.x + dy * right.y;
                        let angle = lat.atan2(fwd);
                        let k = (((angle + HALF_FOV) / (2.0 * HALF_FOV)) * SCENE_RAYS as f32 - 0.5)
                            .round()
                            .clamp(0.0, (SCENE_RAYS - 1) as f32)
                            as usize;
                        let reach = ray_dist[k] + 1.5;
                        vis = dist_sq <= reach * reach;
                    }
                }
                if vis {
                    self.visible_cells[row + gx] = true;
                }
            }
        }

        self.visual_visible.copy_from_slice(&self.visible_cells);
        for (idx, ob) in obstacles.iter().enumerate() {
            if idx >= 32 || hit_mask & (1u32 << idx) == 0 {
                continue;
            }
            let top_pad = if ob.height > LOW_OBSTACLE_THRESHOLD {
                26.0
            } else {
                12.0
            };
            let x0 = ((ob.rect.x - self.bounds.x) / SCENE_CELL)
                .floor()
                .clamp(0.0, (self.grid_w - 1) as f32) as usize;
            let x1 = ((ob.rect.right() - self.bounds.x) / SCENE_CELL)
                .ceil()
                .clamp(0.0, self.grid_w as f32) as usize;
            let y0 = ((ob.rect.y - top_pad - self.bounds.y) / SCENE_CELL)
                .floor()
                .clamp(0.0, (self.grid_h - 1) as f32) as usize;
            let y1 = ((ob.rect.bottom() - self.bounds.y) / SCENE_CELL)
                .ceil()
                .clamp(0.0, self.grid_h as f32) as usize;
            for gy in y0..y1 {
                let row = gy * self.grid_w;
                for gx in x0..x1 {
                    self.visual_visible[row + gx] = true;
                }
            }
        }
    }

    pub fn can_see_point(&self, obstacles: &[crate::arena::Obstacle], target: Vec2) -> bool {
        can_see_obstacles_with_smoke(
            obstacles,
            self.eye,
            self.facing,
            self.jumping,
            &self.smokes,
            target,
        )
    }

    pub fn can_see_wall_only(&self, obstacles: &[crate::arena::Obstacle], target: Vec2) -> bool {
        can_see_obstacles_with_smoke(obstacles, self.eye, self.facing, self.jumping, &[], target)
    }

    pub fn is_world_visible(&self, pos: Vec2) -> bool {
        if !pos.is_finite() || !self.bounds.contains(pos) {
            return false;
        }
        let gx = ((pos.x - self.bounds.x) / SCENE_CELL)
            .floor()
            .clamp(0.0, (self.grid_w - 1) as f32) as usize;
        let gy = ((pos.y - self.bounds.y) / SCENE_CELL)
            .floor()
            .clamp(0.0, (self.grid_h - 1) as f32) as usize;
        self.visible_cells[gy * self.grid_w + gx]
    }

    pub fn is_cell_visible(&self, idx: usize) -> bool {
        self.visual_visible[idx]
    }
}

#[cfg(test)]
mod tests {
    use super::super::board::CellKind;
    use super::*;

    fn empty_board() -> Board {
        Board::blank()
    }

    #[test]
    fn valley_block_culling_matches_full_mask() {
        let mut a = FogOfWar::new(true);
        let mut b = FogOfWar::new(true);
        b.full_scan = true;
        let map = &crate::editor::delta::map().board;
        for (i, t) in crate::editor::delta::points(16).into_iter().enumerate() {
            let eye = board::center(t);
            let dir = Vec2::from_angle(i as f32 * 0.43);
            for fog in [&mut a, &mut b] {
                fog.update(map, i % 2, eye, dir, i % 2 == 0);
            }
            assert!(a.visible_cells == b.visible_cells && a.visual_visible == b.visual_visible);
            assert!(a.visible_tiles == b.visible_tiles && a.visual_explored == b.visual_explored);
        }
    }

    #[test]
    fn cone_120_degrees_and_infinite_range() {
        let board = empty_board();
        let eye = board::center(ivec2(10, 10));
        let facing = Vec2::X;

        // Inside 120 degrees (±59 deg) -> visible at full range
        let deg59 = Vec2::from_angle(59.0f32.to_radians());
        assert!(can_see(&board, eye, facing, false, vec2(625.0, eye.y)));
        assert!(can_see(&board, eye, facing, false, eye + deg59 * 250.0));
        assert!(can_see(
            &board,
            eye,
            facing,
            false,
            eye + vec2(deg59.x, -deg59.y) * 250.0
        ));

        // Outside 120 degrees (±61 deg, 90 deg, behind) -> hidden
        let deg61 = Vec2::from_angle(61.0f32.to_radians());
        assert!(!can_see(&board, eye, facing, false, eye + deg61 * 200.0));
        assert!(!can_see(
            &board,
            eye,
            facing,
            false,
            eye + vec2(deg61.x, -deg61.y) * 200.0
        ));
        assert!(!can_see(&board, eye, facing, false, eye + Vec2::Y * 80.0));
        assert!(!can_see(
            &board,
            eye,
            facing,
            false,
            vec2(eye.x - 20.0, eye.y)
        ));

        // Turning toward -X reverses 120-degree cone
        assert!(can_see(&board, eye, Vec2::NEG_X, false, vec2(20.0, eye.y)));
        assert!(!can_see(
            &board,
            eye,
            Vec2::NEG_X,
            false,
            vec2(625.0, eye.y)
        ));
    }

    #[test]
    fn low_vs_high_obstacle_vision_when_ground_vs_jumping() {
        let mut board = empty_board();
        board.set_cell(ivec2(9, 10), CellKind::WoodLow);
        board.set_cell(ivec2(11, 10), CellKind::StoneLow);
        board.set_cell(ivec2(13, 10), CellKind::StoneHigh);
        let eye = board::center(ivec2(7, 10));
        let behind_first_low = board::center(ivec2(10, 10));
        let behind_two_lows = board::center(ivec2(12, 10));
        let behind_high = board::center(ivec2(15, 10));

        // Ground: blocked by first low obstacle
        assert!(!can_see(&board, eye, Vec2::X, false, behind_first_low));
        assert!(!can_see(&board, eye, Vec2::X, false, behind_two_lows));
        assert!(!can_see(&board, eye, Vec2::X, false, behind_high));

        // Jumping: sees over low obstacles (WoodLow & StoneLow), STILL blocked by StoneHigh
        assert!(can_see(&board, eye, Vec2::X, true, behind_first_low));
        assert!(can_see(&board, eye, Vec2::X, true, behind_two_lows));
        assert!(!can_see(&board, eye, Vec2::X, true, behind_high));

        // Boundary and WoodHigh also block vision even when jumping
        board.set_cell(ivec2(13, 10), CellKind::WoodHigh);
        assert!(!can_see(&board, eye, Vec2::X, true, behind_high));
        board.set_cell(ivec2(13, 10), CellKind::Boundary);
        assert!(!can_see(&board, eye, Vec2::X, true, behind_high));
    }

    #[test]
    fn explored_persists_after_turning_away_or_landing() {
        let mut board = empty_board();
        board.set_cell(ivec2(10, 10), CellKind::StoneLow);
        let eye = board::center(ivec2(7, 10));
        let behind_wall = board::center(ivec2(12, 10));
        let behind_player = board::center(ivec2(3, 10));

        let mut fog = FogOfWar::new(true);
        // Jump while facing +X to reveal behind the low cover
        fog.update(&board, 0, eye, Vec2::X, true);
        assert_eq!(fog.tile_state(ivec2(12, 10)), Visibility::Visible);
        assert_eq!(fog.tile_state(ivec2(3, 10)), Visibility::Unexplored);
        assert!(fog.can_see_point(&board, behind_wall));
        assert!(fog.is_world_visible(behind_wall));
        assert!(!fog.can_see_point(&board, behind_player));
        assert!(!fog.is_world_visible(behind_player));

        // Land back on ground: behind the low cover stays explored, but rival/world point is hidden
        fog.update(&board, 0, eye, Vec2::X, false);
        assert_eq!(fog.tile_state(ivec2(12, 10)), Visibility::Explored);
        assert!(!fog.can_see_point(&board, behind_wall));
        assert!(!fog.is_world_visible(behind_wall));

        // Turn away to -X: explored forward tiles stay Explored, backward area becomes Visible
        fog.update(&board, 0, eye, Vec2::NEG_X, false);
        assert_eq!(fog.tile_state(ivec2(12, 10)), Visibility::Explored);
        assert_eq!(fog.tile_state(ivec2(8, 10)), Visibility::Explored);
        assert_eq!(fog.tile_state(ivec2(3, 10)), Visibility::Visible);
        assert!(fog.can_see_point(&board, behind_player));
    }

    #[test]
    fn scene_vision_checks_120_degrees_and_low_vs_tall_obstacles() {
        use crate::arena::Obstacle;
        let obstacles = [
            Obstacle {
                rect: Rect::new(140.0, 90.0, 20.0, 30.0),
                height: 7.0, // Low rubble
            },
            Obstacle {
                rect: Rect::new(220.0, 90.0, 20.0, 30.0),
                height: 32.0, // Tall pillar
            },
        ];
        let eye = vec2(80.0, 105.0);
        let behind_low = vec2(190.0, 105.0);
        let behind_tall = vec2(280.0, 105.0);
        let outside_120 = eye + Vec2::from_angle(70.0f32.to_radians()) * 100.0;

        assert!(!can_see_obstacles(
            &obstacles,
            eye,
            Vec2::X,
            false,
            behind_low
        ));
        assert!(can_see_obstacles(
            &obstacles,
            eye,
            Vec2::X,
            true,
            behind_low
        ));
        assert!(!can_see_obstacles(
            &obstacles,
            eye,
            Vec2::X,
            true,
            behind_tall
        ));
        assert!(!can_see_obstacles(
            &obstacles,
            eye,
            Vec2::X,
            true,
            outside_120
        ));

        let mut vision = SceneVision::new(Rect::new(0.0, -104.0, 480.0, 476.0));
        vision.update(&obstacles, eye, Vec2::X, true);
        assert!(vision.can_see_point(&obstacles, behind_low));
        assert!(!vision.can_see_point(&obstacles, behind_tall));
        assert!(vision.is_world_visible(vec2(100.0, 105.0)));
    }

    #[test]
    fn smoke_occludes_sightlines_and_caps_inside_vision() {
        let board = empty_board();
        let eye = board::center(ivec2(4, 10));
        let behind_smoke = board::center(ivec2(14, 10));
        let in_front = board::center(ivec2(7, 10));
        let smokes = [SmokeOccluder {
            center: board::center(ivec2(10, 10)),
            radius: 56.0,
        }];

        let mut fog = FogOfWar::new(true);
        fog.update_with_smoke(&board, 0, eye, Vec2::X, true, &smokes);
        assert!(fog.can_see_point(&board, in_front));
        assert!(fog.can_see_wall_only(&board, smokes[0].center));
        assert!(!fog.can_see_point(&board, behind_smoke));
        assert!(!fog.is_world_visible(behind_smoke));

        // Observer standing inside smoke only sees within ~20px, even along clear floor.
        let inside_eye = smokes[0].center;
        let near_inside = inside_eye + Vec2::X * 14.0;
        let far_outside = inside_eye + Vec2::X * 80.0;
        assert!(can_see_with_smoke(
            &board,
            inside_eye,
            Vec2::X,
            false,
            &smokes,
            near_inside
        ));
        assert!(!can_see_with_smoke(
            &board,
            inside_eye,
            Vec2::X,
            false,
            &smokes,
            far_outside
        ));
    }
}
