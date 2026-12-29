use crate::sim_math::*;
use crate::weapon::{FIREARMS, WeaponKind};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Category of an audible gameplay action used for both bot hearing and HUD sound-prints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundKind {
    WalkStep,
    RunStep,
    JumpLand,
    GrenadeBounce,
    Reload,
    Melee,
    Bolt,
    Crate,
    Grenade,
    Gunshot,
    HeavyShot,
    Explosion,
}

impl SoundKind {
    /// Propagation radius in world pixels; sound falls linearly to 0 at this distance.
    pub fn max_dist(self) -> f32 {
        let bal = crate::balance::combat_balance();
        match self {
            Self::WalkStep => bal.sound_walk_step,
            Self::GrenadeBounce => bal.sound_grenade_bounce,
            Self::Melee => 120.0,
            Self::Bolt => 135.0,
            Self::JumpLand => bal.sound_jump_land,
            Self::Reload => 145.0,
            Self::RunStep => bal.sound_run_step,
            Self::Crate => bal.sound_crate,
            Self::Grenade => bal.sound_grenade,
            Self::Gunshot => 330.0,
            Self::HeavyShot => 420.0,
            Self::Explosion => bal.sound_explosion,
        }
    }

    /// Relative base weight for AI noise estimation (`0.0..=1.0`).
    pub const fn loudness(self) -> f32 {
        match self {
            Self::WalkStep => 0.24,
            Self::GrenadeBounce => 0.34,
            Self::Melee => 0.40,
            Self::Bolt => 0.38,
            Self::JumpLand => 0.42,
            Self::Reload => 0.46,
            Self::RunStep => 0.50,
            Self::Crate => 0.65,
            Self::Grenade => 0.72,
            Self::Gunshot => 0.90,
            Self::HeavyShot => 1.00,
            Self::Explosion => 1.00,
        }
    }

    /// Visual persistence on the window-edge HUD in seconds.
    pub const fn ttl(self) -> f32 {
        match self {
            Self::WalkStep => 0.52,
            Self::GrenadeBounce => 0.55,
            Self::RunStep => 0.62,
            Self::JumpLand => 0.68,
            Self::Melee => 0.65,
            Self::Bolt => 0.65,
            Self::Reload => 0.85,
            Self::Grenade => 0.90,
            Self::Crate => 1.05,
            Self::Gunshot => 0.78,
            Self::HeavyShot => 0.92,
            Self::Explosion => 1.15,
        }
    }

    /// Linear strength `1.0 - dist / max_range`, returning `None` once `dist >= max_range`.
    pub fn intensity_for_loudness(loudness: f32, dist: f32) -> Option<f32> {
        if loudness <= 0.0 || dist >= loudness {
            return None;
        }
        Some(((loudness - dist) / loudness).clamp(0.0, 1.0))
    }

    /// Computes perceived intensity at `dist` using this sound's default propagation range.
    #[cfg(test)]
    pub fn intensity_at(self, dist: f32) -> Option<f32> {
        Self::intensity_for_loudness(self.max_dist(), dist)
    }

    /// Maps a firearm to normal gunshot, crossbow bolt, or louder heavy shot.
    pub fn from_weapon(kind: WeaponKind) -> Self {
        match kind {
            WeaponKind::Shotgun | WeaponKind::Rifle => Self::HeavyShot,
            WeaponKind::Crossbow => Self::Bolt,
            _ if kind
                .asset_index()
                .is_some_and(|i| matches!(FIREARMS[i].group, "snipers" | "shotguns" | "dmrs")) =>
            {
                Self::HeavyShot
            }
            _ => Self::Gunshot,
        }
    }
}

/// Raw acoustic event emitted by a fighter, enemy, or world object.
#[derive(Clone, Copy, Debug)]
pub struct SoundEvent {
    pub door:u8,
    pub source: Option<usize>,
    pub pos: Vec2,
    pub kind: SoundKind,
    /// Propagation radius in world pixels (linearly drops to zero at this distance).
    pub loudness: f32,
}

impl SoundEvent {
    pub fn new(source: Option<usize>, pos: Vec2, kind: SoundKind) -> Self {
        Self {
            door:0,
            source,
            pos,
            kind,
            loudness: kind.max_dist(),
        }
    }

    pub const fn with_loudness(
        source: Option<usize>,
        pos: Vec2,
        kind: SoundKind,
        loudness: f32,
    ) -> Self {
        Self {
            door:0,
            source,
            pos,
            kind,
            loudness,
        }
    }
}

/// Active directional sound-print queued for window-edge HUD rendering.
#[derive(Clone, Copy, Debug)]
pub struct SoundPrint {
    pub source: Option<usize>,
    pub pos: Vec2,
    pub kind: SoundKind,
    pub intensity: f32,
    pub age: f32,
    pub ttl: f32,
}

pub fn advance_sound_prints(prints: &mut Vec<SoundPrint>, dt: f32) {
    for p in prints.iter_mut() {
        p.age += dt;
    }
    prints.retain(|p| p.age < p.ttl);
}

/// Returns true for tall solid map cells that force sound waves to diffract around walls.
fn blocks_sound(kind: crate::editor::board::CellKind) -> bool {
    use crate::editor::board::CellKind;
    matches!(
        kind,
        CellKind::Void | CellKind::Boundary | CellKind::StoneHigh | CellKind::WoodHigh
    )
}

/// Propagates a sound event around tall walls using shortest-path acoustic routing.
/// Returns `Some((apparent_pos, effective_dist))` if audible, or `None` if occluded out of range.
pub fn propagate_sound_on_board(
    board: &crate::editor::board::Board,
    listener_pos: Vec2,
    event: SoundEvent,
) -> Option<(Vec2, f32)> {
    route(board, listener_pos, event, &mut Vec::new())
}

pub fn transmission(board: &crate::editor::board::Board, a: Vec2, b: Vec2) -> f32 {
    use crate::editor::board::{CellKind::*, TILE, cell};
    let bal = crate::balance::combat_balance();
    let mut t = cell(a);
    let end = cell(b);
    let d = b - a;
    let step = (end - t).signum();
    let inv = Vec2::splat(TILE) / d.abs();
    let mut next = Vec2::splat(f32::INFINITY);
    for k in 0..2 {
        if step[k] != 0 {
            next[k] = (((t[k] + i32::from(step[k] > 0)) as f32 * TILE - a[k]) / d[k]).abs();
        }
    }
    let mut loss = 0.;
    while t != end {
        let old = next;
        for k in 0..2 {
            if old[k] <= old[1 - k] && t[k] != end[k] {
                t[k] += step[k];
                next[k] = if t[k] == end[k] {
                    f32::INFINITY
                } else {
                    next[k] + inv[k]
                };
            }
        }
        loss += match board.cell_kind(t) {
            Floor => 0.,
            _ if board.glass(t) => bal.loss_glass,
            StoneLow | WoodLow => bal.loss_low,
            StoneHigh if board.material_is(t, b't') => bal.loss_tree,
            StoneHigh if board.material_is(t, b'd') => bal.loss_door,
            StoneHigh if board.observation_windows && t.x <= 19 && (14..=27).contains(&t.y) => {
                bal.loss_shell
            }
            StoneHigh => bal.loss_stone,
            WoodHigh => bal.loss_wood,
            Boundary | Void => bal.loss_shell,
        };
    }
    loss
}
pub fn route(
    board: &crate::editor::board::Board,
    listener_pos: Vec2,
    event: SoundEvent,
    path: &mut Vec<Vec2>,
) -> Option<(Vec2, f32)> {
    let v = event.pos - listener_pos;
    let d = v.length();
    let l = event.loudness;
    if !d.is_finite() || d >= l || !l.is_finite() {
        return None;
    }
    let loss = transmission(board, listener_pos, event.pos);
    let direct = (1. - (d + loss) / l).max(0.);
    let straight = crate::editor::fog::has_line_of_sight(board, listener_pos, event.pos, true);
    let (dir, around, bearing) = if straight {
        if !path.is_empty() {
            path.push(event.pos);
        }
        (Vec2::ZERO, 0., 0.)
    } else if let Some((p, cost, length)) = detour(board, listener_pos, event, path) {
        // Loss and bend penalties determine audibility, not the location of
        // an audible opening. Use its geometric path for the directional cue.
        (
            (p - listener_pos).normalize_or_zero(),
            0.45 * (1. - cost / l).max(0.),
            (1. - length / l).max(0.),
        )
    } else {
        (Vec2::ZERO, 0., 0.)
    };
    let energy = direct.hypot(around).min(1.);
    if energy <= 0. {
        return None;
    }
    let effective = (l * (1. - energy)).max(d);
    let direction = (v.normalize_or_zero() * direct + dir * bearing)
        .try_normalize()
        .unwrap_or(v.normalize_or_zero());
    Some((listener_pos + direction * effective, effective))
}
fn detour(
    board: &crate::editor::board::Board,
    listener_pos: Vec2,
    event: SoundEvent,
    path: &mut Vec<Vec2>,
) -> Option<(Vec2, f32, f32)> {
    use crate::editor::board::{CELLS, TILE, cell, center};
    if event.loudness <= 0.0 {
        return None;
    }
    let straight_delta = event.pos - listener_pos;
    let straight_dist = straight_delta.length();
    if straight_dist < 2.0 {
        return Some((event.pos, straight_dist, straight_dist));
    }
    let src_tile = cell(event.pos);
    let dst_tile = cell(listener_pos);
    let max_cost = ((event.loudness / TILE) * 10.0).ceil() as u16 + 30;
    let radius = i32::from(max_cost / 10) + 1;
    let min = (src_tile - IVec2::splat(radius)).max(IVec2::ZERO);
    let max = (src_tile + IVec2::splat(radius)).min(IVec2::splat(board.side() as i32 - 1));
    if !board.in_bounds(src_tile) || !board.in_bounds(dst_tile) {
        return None;
    }
    let span = max - min + IVec2::ONE;
    let index = |p: IVec2| ((p.y - min.y) * span.x + p.x - min.x) as usize;
    let mut dist = vec![u16::MAX; (span.x * span.y) as usize];
    let mut heap: BinaryHeap<(Reverse<u16>, i32, i32)> = BinaryHeap::new();

    if board.in_bounds(src_tile) {
        dist[index(src_tile)] = 0;
        heap.push((Reverse(0), src_tile.x, src_tile.y));
    }

    const DIRS: [(i32, i32, u16); 8] = [
        (1, 0, 10),
        (-1, 0, 10),
        (0, 1, 10),
        (0, -1, 10),
        (1, 1, 14),
        (1, -1, 14),
        (-1, 1, 14),
        (-1, -1, 14),
    ];

    let mut dst_cost = u16::MAX;
    while let Some((Reverse(cost), x, y)) = heap.pop() {
        if cost > max_cost || cost > dst_cost {
            break;
        }
        let cur = ivec2(x, y);
        let cur_idx = index(cur);
        if cost > dist[cur_idx] {
            continue;
        }
        if cur == dst_tile {
            dst_cost = cost;
            break;
        }
        for (dx, dy, step_cost) in DIRS {
            let nx = x + dx;
            let ny = y + dy;
            let next = ivec2(nx, ny);
            if !board.in_bounds(next) || blocks_sound(board.cell_kind(next)) {
                continue;
            }
            if dx != 0
                && dy != 0
                && (blocks_sound(board.cell_kind(ivec2(x + dx, y)))
                    || blocks_sound(board.cell_kind(ivec2(x, y + dy))))
            {
                continue;
            }
            let next_cost = cost.saturating_add(step_cost);
            if next_cost > max_cost {
                continue;
            }
            let nidx = index(next);
            if next_cost < dist[nidx] {
                dist[nidx] = next_cost;
                heap.push((Reverse(next_cost), nx, ny));
            }
        }
    }

    if dst_cost < u16::MAX && board.in_bounds(dst_tile) {
        let penalty = crate::balance::combat_balance().sound_detour_penalty;
        let path_px = (f32::from(dst_cost) * (TILE * 0.1)).max(straight_dist);
        let detour = (path_px - straight_dist).max(0.0);
        let effective_dist = path_px + detour * penalty;
        if effective_dist >= event.loudness {
            return None;
        }
        // Retrace only optimal edges legal under the forward corner rule.
        let mut trace = dst_tile;
        let mut best_trace = trace;
        for step in 0..CELLS {
            if trace == src_tile || (step >= 3 && path.is_empty()) {
                break;
            }
            let (dx, dy, _) = DIRS.into_iter().find(|&(dx, dy, cost)| {
                let next = trace + ivec2(dx, dy);
                board.in_bounds(next)
                    && dist[index(next)].checked_add(cost) == Some(dist[index(trace)])
                    && (dx == 0
                        || dy == 0
                        || (!blocks_sound(board.cell_kind(trace + ivec2(dx, 0)))
                            && !blocks_sound(board.cell_kind(trace + ivec2(0, dy)))))
            })?;
            trace += ivec2(dx, dy);
            if step < 3 {
                best_trace = trace;
            }
            if !path.is_empty() {
                path.push(if trace == src_tile {
                    event.pos
                } else {
                    center(trace)
                });
            }
        }
        let raw_dir = if best_trace == src_tile {
            event.pos - listener_pos
        } else {
            center(best_trace) - listener_pos
        };
        let base_dir = raw_dir
            .try_normalize()
            .unwrap_or_else(|| straight_delta / straight_dist);
        let detour_ratio = (detour / straight_dist.max(TILE)).clamp(0.0, 1.0);
        let hash = ((src_tile.x.wrapping_mul(73856093)
            ^ src_tile.y.wrapping_mul(19349663)
            ^ dst_tile.x.wrapping_mul(83492791)) as u32)
            % 201;
        let jitter = ((hash as f32 / 100.0) - 1.0) * detour_ratio * 0.18;
        let (sin_j, cos_j) = jitter.sin_cos();
        let dir = vec2(
            base_dir.x * cos_j - base_dir.y * sin_j,
            base_dir.x * sin_j + base_dir.y * cos_j,
        )
        .normalize_or_zero();
        return Some((listener_pos + dir * effective_dist, effective_dist, path_px));
    }

    None
}

/// Adds a HUD sound-print propagated along shortest open paths on `board`.
pub fn push_sound_print_on_board(
    board: &crate::editor::board::Board,
    prints: &mut Vec<SoundPrint>,
    observer_slot: Option<usize>,
    observer_pos: Vec2,
    event: SoundEvent,
) {
    if observer_slot.is_some() && event.source == observer_slot {
        return;
    }
    let Some((apparent_pos, effective_dist)) = propagate_sound_on_board(board, observer_pos, event)
    else {
        return;
    };
    let propagated =
        SoundEvent::with_loudness(event.source, apparent_pos, event.kind, event.loudness);
    let _ = effective_dist;
    push_sound_print(prints, observer_slot, observer_pos, propagated);
}

/// Adds or refreshes a directional window-edge HUD sound-print relative to the current observer.
pub fn push_sound_print(
    prints: &mut Vec<SoundPrint>,
    observer_slot: Option<usize>,
    observer_pos: Vec2,
    event: SoundEvent,
) {
    if observer_slot.is_some() && event.source == observer_slot {
        return;
    }
    let delta = event.pos - observer_pos;
    let dist = delta.length();
    if dist < 2.0 {
        return;
    }
    let Some(intensity) = SoundKind::intensity_for_loudness(event.loudness, dist) else {
        return;
    };
    let dir = delta / dist;
    if let Some(existing) = prints.iter_mut().find(|p| {
        p.kind == event.kind
            && p.source == event.source
            && (p.pos - observer_pos).normalize_or_zero().dot(dir) > 0.968
    }) {
        existing.pos = event.pos;
        existing.intensity = existing.intensity.max(intensity);
        existing.age = 0.0;
        existing.ttl = event.kind.ttl();
        return;
    }
    if prints.len() >= 24 {
        prints.remove(0);
    }
    prints.push(SoundPrint {
        source: event.source,
        pos: event.pos,
        kind: event.kind,
        intensity,
        age: 0.0,
        ttl: event.kind.ttl(),
    });
}

#[derive(Clone, Debug)]
pub struct SoundWaveRay {
    pub points: Vec<(Vec2, f32)>,
}

#[derive(Clone, Debug)]
pub struct SoundWaveVis {
    pub loudness: f32,
    pub speed: f32,
    pub age: f32,
    pub max_age: f32,
    pub rays: Vec<SoundWaveRay>,
}

pub fn advance_sound_waves(waves: &mut Vec<SoundWaveVis>, dt: f32) {
    for wave in waves.iter_mut() {
        wave.age += dt;
    }
    waves.retain(|wave| wave.age < wave.max_age);
}

pub fn trace_sound_wave_rays(
    board: Option<&crate::editor::board::Board>,
    origin: Vec2,
    loudness: f32,
) -> Vec<SoundWaveRay> {
    if loudness <= 1.0 {
        return Vec::new();
    }
    const RAY_COUNT: usize = 16;

    if let Some(board) = board {
        use crate::editor::board::{CELLS, SIDE, TILE, cell, center, index};
        let src_tile = cell(origin);
        if !board.in_bounds(src_tile) {
            return Vec::new();
        }
        let max_cost = ((loudness / TILE) * 10.0).ceil() as u16 + 20;
        let mut dist = vec![u16::MAX; CELLS];
        let mut parent = vec![u32::MAX; CELLS];
        let mut heap: BinaryHeap<(Reverse<u16>, i32, i32)> = BinaryHeap::new();
        let src_idx = index(src_tile);
        dist[src_idx] = 0;
        heap.push((Reverse(0), src_tile.x, src_tile.y));

        const DIRS: [(i32, i32, u16); 8] = [
            (1, 0, 10),
            (-1, 0, 10),
            (0, 1, 10),
            (0, -1, 10),
            (1, 1, 14),
            (1, -1, 14),
            (-1, 1, 14),
            (-1, -1, 14),
        ];

        while let Some((Reverse(cost), x, y)) = heap.pop() {
            if cost > max_cost {
                break;
            }
            let cur = ivec2(x, y);
            let cur_idx = index(cur);
            if cost > dist[cur_idx] {
                continue;
            }
            for (dx, dy, step_cost) in DIRS {
                let nx = x + dx;
                let ny = y + dy;
                let next = ivec2(nx, ny);
                if !board.in_bounds(next) || blocks_sound(board.cell_kind(next)) {
                    continue;
                }
                if dx != 0
                    && dy != 0
                    && (blocks_sound(board.cell_kind(ivec2(x + dx, y)))
                        || blocks_sound(board.cell_kind(ivec2(x, y + dy))))
                {
                    continue;
                }
                let next_cost = cost.saturating_add(step_cost);
                if next_cost > max_cost {
                    continue;
                }
                let nidx = next.y as usize * SIDE + next.x as usize;
                if next_cost < dist[nidx] {
                    dist[nidx] = next_cost;
                    parent[nidx] = cur_idx as u32;
                    heap.push((Reverse(next_cost), nx, ny));
                }
            }
        }

        let penalty = crate::balance::combat_balance().sound_detour_penalty;
        let mut sectors: [Option<(usize, f32)>; RAY_COUNT] = [None; RAY_COUNT];
        for (idx, &cost) in dist.iter().enumerate() {
            if cost == 0 || cost == u16::MAX {
                continue;
            }
            let tile = ivec2((idx % SIDE) as i32, (idx / SIDE) as i32);
            let pos = center(tile);
            let straight_dist = pos.distance(origin);
            let path_px = (f32::from(cost) * (TILE * 0.1)).max(straight_dist);
            let detour = (path_px - straight_dist).max(0.0);
            let eff_dist = path_px + detour * penalty;
            if eff_dist > loudness {
                continue;
            }
            let delta = pos - origin;
            let angle = delta.y.atan2(delta.x);
            let sec = (((angle + std::f32::consts::PI) / std::f32::consts::TAU) * RAY_COUNT as f32)
                .floor() as isize;
            let sec = sec.rem_euclid(RAY_COUNT as isize) as usize;
            if sectors[sec].is_none_or(|(_, best)| eff_dist > best) {
                sectors[sec] = Some((idx, eff_dist));
            }
        }

        let mut rays = Vec::new();
        for sector in sectors.into_iter().flatten() {
            let (end_idx, eff_dist) = sector;
            let mut chain = Vec::new();
            let mut cur = end_idx;
            while cur != u32::MAX as usize {
                chain.push(cur);
                if cur == src_idx {
                    break;
                }
                let p = parent[cur];
                if p == u32::MAX {
                    break;
                }
                cur = p as usize;
            }
            if chain.len() < 2 {
                continue;
            }
            chain.reverse();
            let mut raw_pts = Vec::with_capacity(chain.len());
            for (i, idx) in chain.into_iter().enumerate() {
                if i == 0 {
                    raw_pts.push(origin);
                } else {
                    raw_pts.push(center(ivec2((idx % SIDE) as i32, (idx / SIDE) as i32)));
                }
            }
            let mut cum = Vec::with_capacity(raw_pts.len());
            cum.push(0.0);
            for w in raw_pts.windows(2) {
                let prev = *cum.last().unwrap_or(&0.0);
                cum.push(prev + w[0].distance(w[1]));
            }
            let total = *cum.last().unwrap_or(&0.0);
            if total <= 0.01 {
                continue;
            }
            let scale = (eff_dist.min(loudness)) / total;
            let points = raw_pts
                .into_iter()
                .zip(cum)
                .map(|(p, d)| (p, (d * scale).min(loudness)))
                .collect();
            rays.push(SoundWaveRay { points });
        }
        return rays;
    }

    let phase = ((origin.x * 0.13 + origin.y * 0.07).sin()) * 0.15;
    let step = 14.0_f32;
    let mut rays = Vec::with_capacity(RAY_COUNT);
    for i in 0..RAY_COUNT {
        let angle = phase + (i as f32 / RAY_COUNT as f32) * std::f32::consts::TAU;
        let dir = Vec2::from_angle(angle);
        let mut points = Vec::new();
        points.push((origin, 0.0));
        let mut d = step;
        while d < loudness {
            points.push((origin + dir * d, d));
            d += step;
        }
        points.push((origin + dir * loudness, loudness));
        rays.push(SoundWaveRay { points });
    }
    rays
}

pub fn spawn_sound_wave(
    waves: &mut Vec<SoundWaveVis>,
    board: Option<&crate::editor::board::Board>,
    event: SoundEvent,
) {
    if event.loudness <= 1.0 {
        return;
    }
    let rays = trace_sound_wave_rays(board, event.pos, event.loudness);
    if rays.is_empty() {
        return;
    }
    let speed = crate::balance::combat_balance().sound_speed.max(60.0);
    let travel_time = event.loudness / speed;
    while waves.len() >= 36 {
        waves.remove(0);
    }
    waves.push(SoundWaveVis {
        loudness: event.loudness,
        speed,
        age: 0.0,
        max_age: (travel_time + 0.45).clamp(0.55, 6.0),
        rays,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_print_cutoff_and_linear_distance_scaling() {
        let observer = vec2(100.0, 100.0);
        let mut prints = Vec::new();

        // Walk step beyond max_dist (82px) produces no sound-print.
        push_sound_print(
            &mut prints,
            Some(0),
            observer,
            SoundEvent::new(Some(1), observer + vec2(90.0, 0.0), SoundKind::WalkStep),
        );
        assert!(prints.is_empty());

        // Own sounds never create sound-prints.
        push_sound_print(
            &mut prints,
            Some(0),
            observer,
            SoundEvent::new(Some(0), observer + vec2(10.0, 0.0), SoundKind::Gunshot),
        );
        assert!(prints.is_empty());

        // Exact linear falloff: loudness = 400 -> 0.5 at 200px, 0.25 at 300px, None at >= 400px.
        assert!((SoundKind::intensity_for_loudness(400.0, 200.0).unwrap() - 0.5).abs() < 1e-5);
        assert!((SoundKind::intensity_for_loudness(400.0, 300.0).unwrap() - 0.25).abs() < 1e-5);
        assert_eq!(SoundKind::intensity_for_loudness(400.0, 400.0), None);
        assert_eq!(SoundKind::intensity_for_loudness(0.0, 10.0), None);

        // Closer and louder actions produce strictly stronger intensity.
        let near_shot = SoundKind::Gunshot.intensity_at(40.0).unwrap();
        let far_shot = SoundKind::Gunshot.intensity_at(240.0).unwrap();
        let near_walk = SoundKind::WalkStep.intensity_at(40.0).unwrap();
        assert!(near_shot > far_shot);
        assert!(near_shot > near_walk);

        // Reload within 145px creates a print, and repeated same-direction events merge cleanly.
        for _ in 0..3 {
            push_sound_print(
                &mut prints,
                Some(0),
                observer,
                SoundEvent::new(Some(1), observer + vec2(110.0, 0.0), SoundKind::Reload),
            );
        }
        assert_eq!(prints.len(), 1);
        assert_eq!(prints[0].kind, SoundKind::Reload);
    }

    #[test]
    fn sound_wave_rays_bend_around_wall_and_stay_within_loudness() {
        use crate::editor::board::{Board, CellKind, cell, center};

        let mut board = Board::blank();
        for y in 4..=14 {
            board.set_cell(ivec2(10, y), CellKind::StoneHigh);
        }
        let origin = center(ivec2(8, 9));
        let loudness = 220.0;
        let rays = trace_sound_wave_rays(Some(&board), origin, loudness);
        assert!(!rays.is_empty());
        for ray in &rays {
            assert!(ray.points.len() >= 2);
            assert!((ray.points[0].1 - 0.0).abs() < 1e-4);
            let mut prev_d = -1.0;
            for &(pt, d) in &ray.points {
                assert!(d >= prev_d);
                assert!(d <= loudness + 1e-3);
                assert!(!blocks_sound(board.cell_kind(cell(pt))));
                prev_d = d;
            }
        }
    }
}

#[test]
fn survival_materials_and_energy() {
    use crate::editor::{
        board::{CellKind::*, *},
        delta,
    };
    let mut b = delta::map().board;
    let t = *delta::doors().iter().find(|&&t| !b.wall(t-IVec2::Y) && !b.wall(t+IVec2::Y)).unwrap();
    let site = |key| {
        let i = delta::map().art.iter().position(|&a| a == key).unwrap();
        ivec2((i % delta::N) as i32, (i / delta::N) as i32)
    };
    let a = center(t - IVec2::Y);
    let z = center(t + IVec2::Y);
    let event = SoundEvent::new(None, z, SoundKind::Gunshot);
    assert_eq!(transmission(&b, a, z), 80.);
    b.set_cell(t, Floor);
    let open = propagate_sound_on_board(&b, a, event).unwrap().1;
    b.set_cell(t, StoneHigh);
    assert_eq!(transmission(&b, a, z), 80.);
    assert!(propagate_sound_on_board(&b, a, event).unwrap().1 > open);
    let mut losses = vec![0.];
    for k in [
        StoneLow, StoneHigh, StoneLow, StoneHigh, WoodHigh, StoneHigh, Boundary,
    ] {
        let t = match losses.len() {
            2 => site(b't'),
            3 => site(b'G'),
            4 => t,
            _ => site(b'i'),
        };
        b.set_cell(t, k);
        losses.push(transmission(&b, center(t - IVec2::X), center(t)));
    }
    println!("material loss {losses:?}");
    assert!(losses.windows(2).all(|w| w[0] < w[1]));
    let mut b = Board::blank();
    for y in 0..b.side() as i32 {
        b.set_cell(ivec2(8, y), StoneHigh);
    }
    let eye = center(ivec2(7, 8));
    let e = SoundEvent::new(None, center(ivec2(9, 8)), SoundKind::Gunshot);
    let sealed = propagate_sound_on_board(&b, eye, e).unwrap().1;
    assert!((sealed - 194.).abs() < 0.01);
    b.set_cell(ivec2(8, 11), Floor);
    let (_, via, _) = detour(&b, eye, e, &mut vec![]).unwrap();
    let (pos, d) = propagate_sound_on_board(&b, eye, e).unwrap();
    assert!(
        (1. - d / e.loudness - (1. - sealed / e.loudness).hypot(0.45 * (1. - via / e.loudness)))
            .abs()
            < 1e-5
    );
    assert!((pos - eye).normalize().x > 0.85);
    for x in 8..=9 {
        for y in 0..b.side() as i32 {
            b.set_cell(ivec2(x, y), Boundary);
        }
    }
    assert!(
        propagate_sound_on_board(
            &b,
            eye,
            SoundEvent::new(None, center(ivec2(10, 8)), SoundKind::Gunshot)
        )
        .is_none()
    );
}
#[test]
fn dda_cost() {
    use std::{hint::black_box, time::Instant};
    let b = &crate::editor::delta::map().board;
    let begin = Instant::now();
    let mut sum = 0.;
    for i in 0..200000 {
        let a = vec2(500. + (i % 300) as f32, 900.);
        sum += black_box(transmission(b, a, a + vec2(355., 151.)));
    }
    let ns = begin.elapsed().as_nanos() / 200000;
    println!(
        "DDA n=200000 length=386px mean={ns}ns checksum={sum} board={} bytes",
        std::mem::size_of_val(b)
    );
    if !cfg!(debug_assertions) {
        assert!(ns < 1000);
    }
}

#[test]
fn openings_localize_both_ways_without_changing_attenuation() {
    use crate::editor::board::{Board, CellKind, center};
    let eye = center(ivec2(5, 9));
    let source = center(ivec2(9, 9));
    let mut distances = Vec::new();
    for sign in [-1, 1] {
        let mut b = Board::blank();
        for y in 0..b.side() as i32 {
            if sign * (y - 9) < 6 {
                b.set_cell(ivec2(7, y), CellKind::StoneHigh);
            }
        }
        let event = SoundEvent::with_loudness(Some(1), source, SoundKind::Gunshot, 600.);
        let (point, dist) = propagate_sound_on_board(&b, eye, event).unwrap();
        let dir = (point - eye).normalize();
        assert!(dir.x > 0. && dir.y * sign as f32 > 0.25);
        // Ten axial steps, two diagonals, then two steps over the wall.
        let path = (12. + 2. * 1.4) * 32.;
        let cost = path + (path - 128.) * crate::balance::combat_balance().sound_detour_penalty;
        let direct = 1. - (128. + 130.) / 600.;
        let expected = 600. * (1. - f32::hypot(direct, 0.45 * (1. - cost / 600.)));
        assert!((dist - expected).abs() < 0.0001);
        distances.push(dist);
        println!("opening sign={sign} direction={dir:?} effective={dist} path={path}");
    }
    assert_eq!(distances[0], distances[1]);
}
