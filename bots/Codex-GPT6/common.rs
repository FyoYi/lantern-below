use crate::bots::sdk::*;

/// Official 80-point baseline SDK target version.
pub(crate) const SDK_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CodexMode {
    Elim,
    Loot,
    Loadout,
}

fn expected_ttk(spec: WeaponSpec, armor: ArmorLevel, hit_fraction: f32) -> f32 {
    let reduction = armor.bullet_reduction_pct() as f32 / 100.0;
    let mut armor_left = armor.max_durability_units() as f32 / 100.0;
    let mut hp_left = HP;
    let mut shots = 0u32;
    while hp_left > 0.0 && shots < 40 {
        let raw = (spec.damage_per_shot * hit_fraction).max(0.1);
        let absorbed = (raw * reduction).min(armor_left);
        armor_left -= absorbed;
        hp_left -= raw - absorbed;
        shots += 1;
    }
    let magazine = u32::from(spec.capacity.max(1));
    let reloads = (shots.saturating_sub(1)) / magazine;
    shots.saturating_sub(1) as f32 * spec.fire_interval + reloads as f32 * spec.reload_time
}

pub(crate) fn score_weapon(
    spec: WeaponSpec,
    density: f32,
    target_dist: Option<f32>,
    mode: CodexMode,
) -> f32 {
    if spec.is_melee {
        let bonus = match target_dist {
            Some(d) if d <= spec.range + 6.0 => 3.0,
            _ => -18.0,
        };
        return spec.damage_per_shot * 0.4 + bonus;
    }

    // Favor weapons that stay lethal through the live armor balance table.
    // The weighted TTK term prevents paper-DPS from overrating slow, low-mag guns.
    let hit_fraction = if spec.pellets > 1 {
        target_dist.map_or((0.35 + density * 0.45).clamp(0.30, 0.70), |d| {
            if d <= 48.0 {
                0.96
            } else if d <= 96.0 {
                0.70
            } else if d <= 145.0 {
                0.46
            } else {
                0.24
            }
        })
    } else {
        (1.0 - spec.aim_spread_deg * 0.008).clamp(0.76, 1.0)
    };
    let armor_ttk = [
        ArmorLevel::None,
        ArmorLevel::Lv1,
        ArmorLevel::Lv2,
        ArmorLevel::Lv3,
    ]
    .into_iter()
    .map(|armor| expected_ttk(spec, armor, hit_fraction))
    .sum::<f32>()
        / 4.0;
    let magazine = f32::from(spec.capacity.max(1));
    let burst_rate = if spec.capacity <= 1 {
        spec.damage_per_shot / (spec.fire_interval + spec.reload_time).max(0.1)
    } else {
        spec.estimated_dps
    };
    let sustain_window =
        (magazine - 1.0) * spec.fire_interval + spec.reload_time.max(spec.fire_interval);
    let sustain_rate = spec.damage_per_shot * magazine / sustain_window.max(0.1);
    let mut score = burst_rate * 0.42
        + sustain_rate * 0.32
        + spec.damage_per_shot * 0.55
        + (3.0 - armor_ttk.min(3.0)) * 2.0
        + (spec.range / 360.0).clamp(0.35, 1.35) * 4.2
        + if spec.is_automatic { 2.4 } else { 0.7 }
        + (f32::from(spec.capacity) / 14.0).clamp(0.2, 2.0)
        + spec.move_scale * 2.4
        - spec.reload_time * 0.65
        - spec.aim_spread_deg * 0.25;

    if spec.pellets > 1 {
        score += density * 5.2 + 1.5;
        if density < 0.28 && target_dist.is_none_or(|d| d > 96.0) {
            score -= 8.0;
        }
    }
    if spec.is_automatic {
        score += 3.0;
        if spec.estimated_dps >= 34.0 && spec.capacity >= 18 {
            score += 5.0 + density * 2.0;
        } else if spec.range >= 380.0
            && spec.aim_spread_deg <= 2.0
            && spec.projectile_speed >= 1100.0
        {
            score += 12.0;
        }
    }
    // Reward genuine armor breakpoints, with a stronger average for TDM's Lv1 start.
    let lv1_ttk = expected_ttk(spec, ArmorLevel::Lv1, hit_fraction);
    if lv1_ttk <= 0.001 {
        score += if mode == CodexMode::Loadout {
            11.0
        } else {
            7.0
        };
    } else if lv1_ttk <= spec.fire_interval + 0.001 {
        score += 2.5;
    }
    if density < 0.24 && spec.range >= 400.0 && spec.aim_spread_deg <= 2.4 {
        score += 2.6;
    }
    match mode {
        CodexMode::Elim => {
            score += (spec.range / 420.0).clamp(0.0, 1.4) * 1.6;
        }
        CodexMode::Loot | CodexMode::Loadout => {
            if spec.is_automatic || f32::from(spec.capacity) >= 12.0 {
                score += 1.4;
            }
        }
    }

    if let Some(d) = target_dist {
        if spec.range + 8.0 < d {
            score -= 18.0;
        } else {
            score += 4.5;
        }
        if d <= 125.0 && (spec.pellets > 1 || spec.is_automatic) {
            score += 3.2;
        } else if d > 220.0 && spec.range >= d + 40.0 && spec.aim_spread_deg <= 2.8 {
            score += 3.4;
        }
    }
    score
}

pub(crate) struct CodexBot {
    id: usize,
    mode: CodexMode,
    level: Level,
    brain: BotBrain,
    swap_cooldown: f32,
    last_enemy_pos: Option<Vec2>,
    last_enemy_velocity: Vec2,
    last_enemy_seen: f32,
    last_sound_pos: Option<(Vec2, f32)>,
    active_order: Option<(TeamSignal, Vec2, Option<usize>, f32)>,
    ally_loot_drop: Option<(Vec2, f32)>,
    focus_target: Option<(usize, Vec2, f32)>,
    pending_order_reply: Option<(TeamSignal, Option<Vec2>, f32)>,
    last_order_sent: f32,
    last_share_time: f32,
    last_callout_time: f32,
    cached_goal: IVec2,
    cached_board_ver: u32,
    cached_dist: Vec<u16>,
}

impl CodexBot {
    pub fn new(ctx: BotContext, mode: CodexMode) -> Self {
        Self {
            id: ctx.id,
            mode,
            level: ctx.level,
            brain: BotBrain::new(ctx.id, ctx.spawn),
            swap_cooldown: 0.0,
            last_enemy_pos: None,
            last_enemy_velocity: Vec2::ZERO,
            last_enemy_seen: -100.0,
            last_sound_pos: None,
            active_order: None,
            ally_loot_drop: None,
            focus_target: None,
            pending_order_reply: None,
            last_order_sent: -10.0,
            last_share_time: -10.0,
            last_callout_time: -10.0,
            cached_goal: ivec2(-1, -1),
            cached_board_ver: u32::MAX,
            cached_dist: vec![u16::MAX; CELLS],
        }
    }

    fn best_weapon_in(
        &self,
        board: &Board,
        available: &[WeaponKind],
        fallback: WeaponKind,
    ) -> WeaponKind {
        let density = board.density() as f32 / 100.0;
        available
            .iter()
            .copied()
            .max_by(|&a, &b| {
                let sa = score_weapon(weapon_spec(a), density, None, self.mode);
                let sb = score_weapon(weapon_spec(b), density, None, self.mode);
                sa.total_cmp(&sb)
            })
            .unwrap_or(fallback)
    }

    fn try_tactical_throw(&self, obs: &BotView<'_>) -> Option<GrenadeThrow> {
        let (kind, count) = obs.throwable?;
        if count == 0 || obs.grenade_cooldown > 0.0 {
            return None;
        }

        let enemy = obs.visible_enemies.iter().min_by(|a, b| {
            a.pos
                .distance_squared(obs.pos)
                .total_cmp(&b.pos.distance_squared(obs.pos))
        });

        let ally_unsafe = |p: Vec2, safe_r: f32| -> bool {
            let r2 = safe_r * safe_r;
            obs.teammates
                .iter()
                .any(|t| t.pos.distance_squared(p) <= r2)
        };

        match kind {
            GrenadeKind::Smoke => {
                let hurt_recently = obs.time - obs.last_hurt < 1.2;
                let under_fire = !obs.incoming_shots.is_empty();
                let endangered_ally = obs
                    .teammates
                    .iter()
                    .filter(|t| t.hp < 5.5 && t.pos.distance(obs.pos) <= 180.0)
                    .min_by(|a, b| a.hp.total_cmp(&b.hp));
                let should_smoke = (obs.hp <= 7.2 && (hurt_recently || under_fire))
                    || endangered_ally.is_some()
                    || (self.mode == CodexMode::Loot
                        && enemy.is_some_and(|e| !e.invuln && e.pos.distance(obs.pos) > 135.0)
                        && !obs.visible_crates.is_empty());
                if !should_smoke {
                    return None;
                }
                let raw_target = if let Some(ally) = endangered_ally {
                    if let Some(e) = enemy {
                        ally.pos + (e.pos - ally.pos).normalize_or_zero() * 34.0
                    } else {
                        ally.pos
                    }
                } else if let Some(cr) = obs.visible_crates.first() {
                    cr.pos
                } else if let Some(e) = enemy {
                    obs.pos + (e.pos - obs.pos).normalize_or_zero() * 52.0
                } else {
                    obs.pos + obs.facing * 42.0
                };
                let target = clamp_throw_point(obs.pos, raw_target, MIN_THROW_RANGE);
                Some(GrenadeThrow {
                    kind,
                    target,
                    fuse: Some((SMOKE_FUSE * 0.7).max(0.45)),
                })
            }
            GrenadeKind::Frag => {
                if obs.team_state.play_mode == PlayMode::TeamDeathmatch
                    && obs.team_state.team_size >= 2
                {
                    return None;
                }
                let candidate = enemy.map(|e| (e.pos, e.velocity, e.invuln)).or_else(|| {
                    (obs.time - self.last_enemy_seen <= 2.0)
                        .then_some(self.last_enemy_pos)
                        .flatten()
                        .map(|p| (p, Vec2::ZERO, false))
                })?;
                if candidate.2 {
                    return None;
                }
                let lead_pos = candidate.0 + candidate.1 * 0.35;
                let dist = obs.pos.distance(lead_pos);
                let team_margin = if obs.team_state.team_size >= 2 {
                    100.0
                } else {
                    20.0
                };
                let self_margin = 120.0;
                // Keep strict blast safety distance (>= 62px) and protect teammates from friendly splash zones.
                if !(FRAG_RADIUS + self_margin..=MAX_THROW_RANGE).contains(&dist)
                    || ally_unsafe(lead_pos, FRAG_RADIUS + team_margin)
                {
                    return None;
                }
                let flight = (0.36 + dist / 290.0).clamp(0.40, 0.98);
                Some(GrenadeThrow {
                    kind,
                    target: lead_pos,
                    fuse: Some((flight + 0.12).clamp(0.45, FRAG_FUSE)),
                })
            }
            GrenadeKind::Incendiary => {
                // A long lived fire patch can be re-entered after any later
                // movement decision, including in Solo. Do not create one in TDM.
                if obs.team_state.play_mode == PlayMode::TeamDeathmatch {
                    return None;
                }
                let candidate = enemy.map(|e| (e.pos, e.invuln)).or_else(|| {
                    (obs.time - self.last_enemy_seen <= 1.6)
                        .then_some(self.last_enemy_pos)
                        .flatten()
                        .map(|p| (p, false))
                })?;
                if candidate.1 {
                    return None;
                }
                let dist = obs.pos.distance(candidate.0);
                if !(66.0 + 120.0..=MAX_THROW_RANGE).contains(&dist)
                    || ally_unsafe(candidate.0, 90.0)
                {
                    return None;
                }
                Some(GrenadeThrow {
                    kind,
                    target: candidate.0,
                    fuse: None,
                })
            }
        }
    }

    fn want_interact(&self, obs: &BotView<'_>, density: f32) -> (bool, Option<Vec2>) {
        let cur_spec = weapon_spec(obs.weapon_kind);
        let cur_score = score_weapon(cur_spec, density, None, self.mode);
        let has_free_primary = obs.loadout_slots[SLOT_PRIMARY_1].is_none()
            || obs.loadout_slots[SLOT_PRIMARY_2].is_none();

        let near_useful_crate = obs.visible_crates.iter().any(|c| {
            obs.pos.distance(c.pos) <= INTERACT_RADIUS
                && (cur_spec.is_melee
                    || cur_spec.is_sidearm
                    || has_free_primary
                    || obs.throwable.is_none())
        });

        let is_good_drop = |d: &DropInfo| -> bool {
            if d.ttl < 1.0 {
                return false;
            }
            if let Some(armor) = d.armor
                && armor.is_upgrade_over(obs.armor)
            {
                return true;
            }
            if let Some((gkind, _)) = d.throwable {
                return match obs.throwable {
                    None => true,
                    Some((held, count)) => held == gkind && count < MAX_THROWABLE_STACK,
                };
            }
            if let Some(w) = d.weapon {
                let spec = weapon_spec(w);
                if spec.is_melee {
                    return false;
                }
                if !spec.is_sidearm && has_free_primary {
                    return true;
                }
                return score_weapon(spec, density, None, self.mode) > cur_score + 0.5;
            }
            false
        };

        let near_drop = obs
            .visible_drops
            .iter()
            .any(|d| obs.pos.distance(d.pos) <= INTERACT_RADIUS && is_good_drop(d));

        let opportunistic_loot = if obs.visible_enemies.is_empty() && obs.hp >= 6.5 {
            obs.visible_drops
                .iter()
                .filter(|d| is_good_drop(d) && obs.pos.distance(d.pos) <= 92.0)
                .min_by(|a, b| {
                    a.pos
                        .distance_squared(obs.pos)
                        .total_cmp(&b.pos.distance_squared(obs.pos))
                })
                .map(|d| d.pos)
        } else {
            None
        };

        (near_useful_crate || near_drop, opportunistic_loot)
    }

    fn pick_switch_slot(&self, obs: &BotView<'_>, density: f32) -> Option<usize> {
        if self.swap_cooldown > 0.0 {
            return None;
        }
        let cur_spec = weapon_spec(obs.weapon_kind);
        let enemy_dist = obs
            .visible_enemies
            .iter()
            .map(|e| obs.pos.distance(e.pos))
            .min_by(f32::total_cmp);

        // Emergency swap mid-fight if active gun ran dry/reloading, or auto-equip firearm over melee.
        let mag_dry_in_combat =
            enemy_dist.is_some() && (obs.ammo.is_some_and(|(r, _)| r == 0) || obs.reloading);
        if cur_spec.is_melee || mag_dry_in_combat {
            let best_backup = (0..SLOT_THROWABLE)
                .filter(|&idx| idx != obs.active_slot)
                .filter_map(|idx| match obs.loadout_slots[idx] {
                    Some(SlotEntry {
                        item: SlotItem::Weapon(w),
                        ammo,
                        ..
                    }) => {
                        let s = weapon_spec(w);
                        let has_rounds = s.is_melee || ammo.is_none_or(|r| r > 0);
                        (!s.is_melee && has_rounds)
                            .then_some((idx, score_weapon(s, density, enemy_dist, self.mode)))
                    }
                    _ => None,
                })
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((idx, _)) = best_backup {
                return Some(idx);
            }
        }

        let d = enemy_dist?;
        let active_score = score_weapon(cur_spec, density, Some(d), self.mode);
        (0..SLOT_THROWABLE)
            .filter(|&idx| idx != obs.active_slot)
            .filter_map(|idx| match obs.loadout_slots[idx] {
                Some(SlotEntry {
                    item: SlotItem::Weapon(w),
                    ammo,
                    ..
                }) => {
                    let s = weapon_spec(w);
                    let has_rounds = s.is_melee || ammo.is_none_or(|r| r > 0);
                    if !has_rounds || s.is_melee {
                        return None;
                    }
                    let sc = score_weapon(s, density, Some(d), self.mode);
                    (sc > active_score + 3.5).then_some((idx, sc))
                }
                _ => None,
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(idx, _)| idx)
    }
    fn step_toward_world(
        &mut self,
        board: &Board,
        board_version: u32,
        from: Vec2,
        goal: Vec2,
    ) -> Vec2 {
        let from_tile = cell(from);
        let goal_tile = cell(goal);
        if from_tile == goal_tile {
            return (goal - from).normalize_or_zero();
        }
        if self.cached_goal != goal_tile
            || self.cached_board_ver != board_version
            || self.cached_dist.len() < CELLS
        {
            if self.cached_dist.len() < CELLS {
                self.cached_dist.resize(CELLS, u16::MAX);
            }
            board.distances_into(goal_tile, &mut self.cached_dist);
            self.cached_goal = goal_tile;
            self.cached_board_ver = board_version;
        }
        let mut best_next: Option<(u16, IVec2)> = None;
        for d in [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y] {
            let n = from_tile + d;
            if board.in_bounds(n) && !board.wall(n) {
                let dist = self.cached_dist[index(n)];
                if dist != u16::MAX && best_next.is_none_or(|(bd, _)| dist < bd) {
                    best_next = Some((dist, n));
                }
            }
        }
        if let Some((_, next_tile)) = best_next {
            (center(next_tile) - from).normalize_or_zero()
        } else {
            (goal - from).normalize_or_zero()
        }
    }

    fn nearest_walkable_world(board: &Board, raw: Vec2) -> Vec2 {
        let target = cell(raw);
        if board.in_bounds(target) && !board.wall(target) {
            return center(target);
        }
        let side = board.side() as i32;
        let mut best = None;
        for dy in -3..=3 {
            for dx in -3..=3 {
                let t = target + ivec2(dx, dy);
                if t.x >= 0 && t.y >= 0 && t.x < side && t.y < side && !board.wall(t) {
                    let d = dx * dx + dy * dy;
                    if best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, center(t)));
                    }
                }
            }
        }
        best.map_or(raw, |(_, p)| p)
    }

    fn try_share_spare_gear(
        &mut self,
        obs: &BotView<'_>,
        density: f32,
    ) -> Option<(Vec2, Option<BotDropAction>, Option<TeamPacket>)> {
        if obs.teammates.is_empty()
            || !obs.visible_enemies.is_empty()
            || obs.hp < 6.5
            || obs.time - self.last_share_time < 4.5
        {
            return None;
        }
        let mut spare_best: Option<(usize, f32)> = None;
        for idx in 0..SLOT_THROWABLE {
            if idx == obs.active_slot {
                continue;
            }
            if let Some(SlotEntry {
                item: SlotItem::Weapon(w),
                ..
            }) = obs.loadout_slots[idx]
            {
                let spec = weapon_spec(w);
                if !spec.is_melee && !spec.is_sidearm {
                    let sc = score_weapon(spec, density, None, self.mode);
                    if spare_best.is_none_or(|(_, best)| sc > best) {
                        spare_best = Some((idx, sc));
                    }
                }
            }
        }
        let (spare_slot, spare_score) = spare_best?;
        let ally = obs
            .teammates
            .iter()
            .filter(|t| {
                let ts = score_weapon(weapon_spec(t.weapon), density, None, self.mode);
                t.pos.distance(obs.pos) <= 155.0 && spare_score > ts + 1.4
            })
            .min_by(|a, b| {
                a.pos
                    .distance_squared(obs.pos)
                    .total_cmp(&b.pos.distance_squared(obs.pos))
            })?;
        let dist = obs.pos.distance(ally.pos);
        if dist <= 54.0 {
            let drop_pos = obs.pos + (ally.pos - obs.pos).normalize_or_zero() * 18.0;
            self.last_share_time = obs.time;
            Some((
                Vec2::ZERO,
                Some(BotDropAction::Slot(spare_slot)),
                Some(TeamPacket::order(
                    TeamSignal::LootDrop,
                    Some(ally.id),
                    Some(drop_pos),
                    None,
                )),
            ))
        } else {
            Some((
                self.step_toward_world(obs.board, obs.board_version, obs.pos, ally.pos),
                None,
                None,
            ))
        }
    }

    fn ingest_team_msg(&mut self, msg: TeamMessage) {
        self.brain.on_team_message(msg);
        if msg.packet.signal == TeamSignal::FocusTarget {
            self.focus_target = msg
                .packet
                .target_id
                .zip(msg.packet.pos)
                .map(|(id, pos)| (id, pos, msg.time));
        }
        let is_for_me = msg.packet.assignee.is_none() || msg.packet.assignee == Some(self.id);
        if !is_for_me {
            return;
        }
        if matches!(
            msg.packet.signal,
            TeamSignal::EnemySpotted
                | TeamSignal::FocusTarget
                | TeamSignal::NeedBackup
                | TeamSignal::Regroup
                | TeamSignal::PushZone
                | TeamSignal::AssignFlank
                | TeamSignal::AssignSuppress
                | TeamSignal::AssignLoot
                | TeamSignal::LootDrop
        ) {
            self.pending_order_reply = Some((msg.packet.signal, msg.packet.pos, msg.time));
        }
        if msg.packet.signal == TeamSignal::LootDrop
            && let Some(pos) = msg.packet.pos
        {
            self.ally_loot_drop = Some((pos, msg.time));
            return;
        }
        if matches!(
            msg.packet.signal,
            TeamSignal::AssignFlank | TeamSignal::AssignSuppress | TeamSignal::AssignLoot
        ) && let Some(pos) = msg.packet.pos
        {
            self.active_order = Some((msg.packet.signal, pos, msg.packet.target_id, msg.time));
        }
    }

    fn issue_leader_orders(&mut self, obs: &BotView<'_>, density: f32) -> Option<TeamPacket> {
        if obs.team_state.team_size < 2
            || obs.teammates.is_empty()
            || obs.time - self.last_order_sent < 1.4
        {
            return None;
        }
        let leader_id = obs
            .teammates
            .iter()
            .map(|t| t.id)
            .chain(std::iter::once(obs.id))
            .min()
            .unwrap_or(obs.id);
        if obs.id != leader_id {
            return None;
        }
        if let Some(enemy) = obs
            .visible_enemies
            .iter()
            .filter(|e| !e.invuln)
            .min_by(|a, b| {
                a.hp.total_cmp(&b.hp)
                    .then_with(|| a.armor.tier().cmp(&b.armor.tier()))
            })
        {
            // Broadcast the high-impact target to all living allies. A shared
            // target prevents the squad from splitting damage across enemies.
            self.last_order_sent = obs.time;
            #[cfg(test)]
            let remember_duo_focus = std::env::var_os("CODEX_TEAM_TARGET_PURSUIT").is_some();
            #[cfg(not(test))]
            let remember_duo_focus = true;
            if obs.team_state.team_size == 2 && remember_duo_focus {
                self.focus_target = Some((enemy.id, enemy.pos, obs.time));
            }
            return Some(TeamPacket::quick(
                TeamSignal::FocusTarget,
                Some(enemy.pos),
                Some(enemy.id),
            ));
        }
        if let Some(best_drop) = obs.visible_drops.iter().find(|d| {
            d.armor.is_some_and(|a| !a.is_upgrade_over(obs.armor))
                || d.weapon
                    .is_some_and(|w| score_weapon(weapon_spec(w), density, None, self.mode) > 6.5)
        }) {
            if let Some(neediest) = obs.teammates.iter().min_by(|a, b| {
                let sa = score_weapon(weapon_spec(a.weapon), density, None, self.mode)
                    + f32::from(a.armor.tier()) * 2.0;
                let sb = score_weapon(weapon_spec(b.weapon), density, None, self.mode)
                    + f32::from(b.armor.tier()) * 2.0;
                sa.total_cmp(&sb)
            }) {
                self.last_order_sent = obs.time;
                return Some(TeamPacket::order(
                    TeamSignal::AssignLoot,
                    Some(neediest.id),
                    Some(best_drop.pos),
                    None,
                ));
            }
        }
        let max_spread = obs
            .teammates
            .iter()
            .map(|t| t.pos.distance(obs.pos))
            .fold(0.0_f32, f32::max);
        if max_spread > 235.0 {
            self.last_order_sent = obs.time;
            return Some(TeamPacket::quick(TeamSignal::Regroup, Some(obs.pos), None));
        }
        None
    }
}

fn clamp_throw_point(from: Vec2, target: Vec2, min_dist: f32) -> Vec2 {
    let delta = target - from;
    let dist = delta.length();
    if dist < 0.01 {
        from + Vec2::X * min_dist
    } else if dist < min_dist {
        from + delta / dist * min_dist
    } else if dist > MAX_THROW_RANGE {
        from + delta / dist * MAX_THROW_RANGE
    } else {
        target
    }
}

/// Applies a final movement safety layer after all tactical, loot, and pursuit
/// overrides. It uses only hazards currently exposed by the Bot SDK view.
fn avoid_visible_explosive_hazards(obs: &BotView<'_>, input: &mut BotInput) {
    if obs.team_state.play_mode != PlayMode::TeamDeathmatch {
        return;
    }
    let dangerous_grenade = |t: &GrenadeThreat| {
        t.fuse > 0.0
            && t.fuse <= 1.75
            && matches!(t.kind, GrenadeKind::Frag | GrenadeKind::Incendiary)
    };
    let has_fire = obs.fire_hazards.iter().any(|h| h.remaining > 0.0);
    let has_grenade = obs.grenade_threats.iter().any(|t| dangerous_grenade(t));
    if !has_fire && !has_grenade {
        return;
    }

    let intended = input.movement.normalize_or_zero();
    let probe = obs.board.move_body(obs.pos, intended * 42.0);
    let unsafe_here = |p: Vec2| {
        obs.fire_hazards
            .iter()
            .filter(|h| h.remaining > 0.0)
            .any(|h| p.distance(h.pos) < h.radius + 15.0)
            || obs
                .grenade_threats
                .iter()
                .filter(|t| dangerous_grenade(t))
                .any(|t| {
                    let center = t.pos + t.velocity * t.fuse.min(0.45);
                    p.distance(center) < t.radius + 20.0
                })
    };
    if !unsafe_here(obs.pos) && !unsafe_here(probe) {
        return;
    }

    let away = obs
        .fire_hazards
        .iter()
        .filter(|h| h.remaining > 0.0)
        .map(|h| (obs.pos - h.pos).normalize_or_zero())
        .fold(Vec2::ZERO, |sum, dir| sum + dir)
        .normalize_or_zero()
        + obs
            .grenade_threats
            .iter()
            .filter(|t| dangerous_grenade(t))
            .map(|t| {
                let center = t.pos + t.velocity * t.fuse.min(0.45);
                (obs.pos - center).normalize_or_zero()
            })
            .fold(Vec2::ZERO, |sum, dir| sum + dir);
    let away = away.normalize_or_zero();
    let side = if intended != Vec2::ZERO {
        intended.perp()
    } else if away != Vec2::ZERO {
        away.perp()
    } else {
        Vec2::Y
    };
    let diagonal = (Vec2::X + Vec2::Y).normalize_or_zero();
    let candidates = [
        intended,
        away,
        side,
        -side,
        -intended,
        Vec2::X,
        -Vec2::X,
        Vec2::Y,
        -Vec2::Y,
        diagonal,
        Vec2::new(diagonal.x, -diagonal.y),
        Vec2::new(-diagonal.x, diagonal.y),
        -diagonal,
    ];
    let mut best = intended;
    let mut best_score = f32::INFINITY;
    for dir in candidates {
        if dir == Vec2::ZERO {
            continue;
        }
        let dir = dir.normalize_or_zero();
        let mid = obs.board.move_body(obs.pos, dir * 22.0);
        let end = obs.board.move_body(obs.pos, dir * 46.0);
        let fire_cost = |p: Vec2| {
            obs.fire_hazards
                .iter()
                .filter(|h| h.remaining > 0.0)
                .map(|h| (h.radius + 15.0 - p.distance(h.pos)).max(0.0).powi(2))
                .sum::<f32>()
                + obs
                    .grenade_threats
                    .iter()
                    .filter(|t| dangerous_grenade(t))
                    .map(|t| {
                        let center = t.pos + t.velocity * t.fuse.min(0.45);
                        (t.radius + 20.0 - p.distance(center)).max(0.0).powi(2)
                    })
                    .sum::<f32>()
        };
        let progress_penalty = if intended == Vec2::ZERO {
            0.0
        } else {
            (1.0 - dir.dot(intended)).max(0.0) * 24.0
        };
        let score = fire_cost(mid) * 0.65 + fire_cost(end) + progress_penalty;
        if score < best_score {
            best_score = score;
            best = dir;
        }
    }
    if best != Vec2::ZERO {
        input.movement = best;
        input.run = true;
    }
}

#[cfg(test)]
static CODEX_FIRST_SEEN_BY_ID: std::sync::Mutex<[Option<f32>; MAX_SLOTS]> =
    std::sync::Mutex::new([None; MAX_SLOTS]);
#[cfg(test)]
static CODEX_REACQUISITIONS_BY_WINDOW: std::sync::Mutex<[u32; 3]> = std::sync::Mutex::new([0; 3]);
#[cfg(test)]
static CODEX_LOST_SIGHT_MOVEMENT_BY_MODE: std::sync::Mutex<[[u32; 2]; 4]> =
    std::sync::Mutex::new([[0; 2]; 4]);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::combat::{Battle, MatchRules};
    use std::collections::HashSet;
    use std::time::Instant;

    fn team_match(team_size: usize, seed: u64, codex_first: bool) -> (Battle, usize) {
        team_match_with_weapon(team_size, seed, codex_first, None)
    }

    fn team_match_with_weapon(
        team_size: usize,
        seed: u64,
        codex_first: bool,
        codex_weapon: Option<WeaponKind>,
    ) -> (Battle, usize) {
        let total = team_size * 2;
        let (board, spawns) = Board::generate_level(seed, total);
        let mut slots = [Slot::empty(spawns[0]); MAX_SLOTS];
        for i in 0..total {
            let on_codex = if codex_first {
                i < team_size
            } else {
                i >= team_size
            };
            slots[i] = Slot {
                role: Role::Author(if on_codex {
                    "Codex-GPT6"
                } else {
                    "Antigravity-Gemini4Neon"
                }),
                weapon: WeaponKind::Carbine,
                tile: spawns[i],
                armor: ArmorLevel::Lv1,
            };
        }
        let config = MatchConfig {
            mode: MatchMode::LoadoutDeathmatch,
            target_kills: (8 + team_size * 2) as u16,
            crate_interval: 12,
            crate_count: 2,
            crate_pool: default_crate_pool(),
        };
        let mut rules = MatchRules::default();
        rules.play_mode = PlayMode::TeamDeathmatch;
        rules.team_preset = match team_size {
            1 => TeamPreset::Solo,
            2 => TeamPreset::Duo,
            _ => TeamPreset::Squad,
        };
        let (tuning, profiles) = crate::bots::sdk::active_tuning_and_profiles();
        let mut battle =
            Battle::new_with_rules(board, slots, config, rules, seed, &tuning, &profiles);
        let codex_team = if codex_first { 0 } else { 1 };
        if let Some(kind) = codex_weapon {
            for i in 0..total {
                if (i < team_size) == (codex_team == 0)
                    && let Some(fighter) = battle.fighters[i].as_mut()
                {
                    fighter.slot.weapon = kind;
                    fighter.pending_weapon = kind;
                    fighter.loadout = crate::grenade::Loadout::single_weapon(kind);
                }
            }
        }
        (battle, codex_team)
    }

    #[test]
    #[ignore = "prints live weapon ratings to calibrate selection"]
    fn codex_weapon_diagnostic() {
        let (board, _) = Board::generate_level(8700, 8);
        let density = board.density() as f32 / 100.0;
        for spec in available_weapon_specs() {
            println!(
                "[WEAPON] {:?} class={:?} dmg={:.1}x{} interval={:.2} cap={} reload={:.2} speed={:.0} range={:.0} dps={:.1} score={:.2} TTK-Lv1={:.2}",
                spec.kind,
                spec.class,
                spec.damage_per_shot,
                spec.pellets,
                spec.fire_interval,
                spec.capacity,
                spec.reload_time,
                spec.projectile_speed,
                spec.range,
                spec.estimated_dps,
                score_weapon(spec, density, None, CodexMode::Loadout),
                expected_ttk(
                    spec,
                    ArmorLevel::Lv1,
                    if spec.pellets > 1 { 0.52 } else { 1.0 }
                )
            );
        }
    }

    #[test]
    fn codex_breakpoint_and_spawn_policy() {
        let (board, spawns) = Board::generate_level(712, 8);
        let specs = available_weapon_specs();
        let crossbow = specs
            .iter()
            .find(|s| s.kind == WeaponKind::Crossbow)
            .unwrap();
        let carbine = specs
            .iter()
            .find(|s| s.kind == WeaponKind::Carbine)
            .unwrap();
        assert!((expected_ttk(*crossbow, ArmorLevel::Lv1, 1.0) - 2.95).abs() < 0.001);
        assert!(
            score_weapon(*carbine, 0.22, None, CodexMode::Loadout)
                > score_weapon(*crossbow, 0.22, None, CodexMode::Loadout)
        );

        let ctx = BotContext {
            id: 1,
            spawn: center(spawns[0]),
            level: Level::Hard,
            seed: 712,
        };
        let mut bot = CodexBot::new(ctx, CodexMode::Loadout);
        let choice = bot.choose_opening_spawn_point(&board, &spawns, &[0], WeaponKind::Carbine);
        assert!(choice < spawns.len());
        assert_ne!(
            choice, 0,
            "second teammate should use a separate nearby lane"
        );
        assert!(!board.wall(spawns[choice]));
    }

    #[test]
    #[ignore = "short real TDM decision trace"]
    fn codex_drive_trace_sample() {
        let (mut battle, _) = team_match(1, 8700, true);
        for _ in 0..(100 * 60) {
            battle.update(None, 1.0 / 60.0);
            if battle.is_finished() {
                break;
            }
        }
    }

    #[test]
    #[ignore = "short real duo decision trace"]
    fn codex_duo_drive_trace_sample() {
        let (mut battle, _) = team_match(2, 8700, true);
        for _ in 0..(100 * 60) {
            battle.update(None, 1.0 / 60.0);
            if battle.is_finished() {
                break;
            }
        }
    }

    #[test]
    #[ignore = "release-mode real TDM benchmark"]
    fn codex_true_tdm_vs_neon() {
        let seeds = std::env::var("CODEX_TDM_SEEDS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(8usize);
        let seed_start = std::env::var("CODEX_TDM_SEED_START")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(8700u64);
        let only_solo = std::env::var_os("CODEX_TDM_ONLY_SOLO").is_some();
        println!("[TDM seed set] start={seed_start} seeds={seeds}");
        for team_size in if only_solo {
            vec![1usize]
        } else {
            vec![1, 2, 4]
        } {
            *CODEX_REACQUISITIONS_BY_WINDOW.lock().unwrap() = [0; 3];
            *CODEX_LOST_SIGHT_MOVEMENT_BY_MODE.lock().unwrap() = [[0; 2]; 4];
            let mut codex_wins = 0usize;
            let mut completed_losses = 0usize;
            let mut completed_matches = 0usize;
            let mut timed_out_matches = 0usize;
            let mut timeout_score_leads = 0usize;
            let mut equal_kill_timeouts = 0usize;
            let mut exact_score_ties = 0usize;
            let mut codex_kills = 0u32;
            let mut neon_kills = 0u32;
            let mut codex_damage = 0u32;
            let mut neon_damage = 0u32;
            let mut codex_deaths = 0u32;
            let mut neon_deaths = 0u32;
            let mut codex_explosive_deaths = 0u32;
            let mut codex_friendly_kills = 0u32;
            let mut codex_self_kills = 0u32;
            let mut codex_friendly_damage = 0u32;
            let mut codex_self_damage = 0u32;
            let mut codex_melee_deaths = 0u32;
            let mut codex_weapon_deaths = Vec::<(WeaponKind, u32)>::new();
            let mut codex_crate_opens = 0u32;
            let mut neon_crate_opens = 0u32;
            let mut updates = 0u64;
            let mut elapsed_us = 0u64;
            let mut first_codex_score_seconds = 0.0f64;
            let mut first_neon_score_seconds = 0.0f64;
            let mut first_codex_death_seconds = 0.0f64;
            let mut matches_with_codex_score = 0usize;
            let mut codex_no_score_matches = 0usize;
            let mut matches_with_neon_score = 0usize;
            let mut matches_with_codex_death = 0usize;
            let mut matches_with_multiple_deaths_before_score = 0usize;
            let mut total_deaths_before_score = 0usize;
            let mut first_codex_discovery_seconds = 0.0f64;
            let mut first_codex_to_score_seconds = 0.0f64;
            let mut matches_with_codex_discovery = 0usize;
            let mut matches_with_codex_discovery_and_score = 0usize;
            let mut codex_stationary_matches = 0usize;
            let mut neon_stationary_matches = 0usize;
            for seed_idx in 0..seeds as u64 {
                for codex_first in [true, false] {
                    let (mut battle, codex_team) =
                        team_match(team_size, seed_start + seed_idx, codex_first);
                    *CODEX_FIRST_SEEN_BY_ID.lock().unwrap() = [None; MAX_SLOTS];
                    if seed_idx == 0 && codex_first {
                        let codex_start: Vec<_> = (0..team_size)
                            .filter_map(|j| {
                                battle.fighters[if codex_team == 0 { j } else { j + team_size }]
                                    .as_ref()
                            })
                            .map(|f| f.slot.weapon)
                            .collect();
                        let neon_start: Vec<_> = (0..team_size)
                            .filter_map(|j| {
                                battle.fighters[if codex_team == 0 { j + team_size } else { j }]
                                    .as_ref()
                            })
                            .map(|f| f.slot.weapon)
                            .collect();
                        println!(
                            "[TDM weapon start {}v{}] Codex={codex_start:?} Neon={neon_start:?}",
                            team_size, team_size
                        );
                    }
                    let mut processed_events = HashSet::new();
                    let mut first_codex_score = None;
                    let mut first_neon_score = None;
                    let mut first_codex_death = None;
                    let mut deaths_before_first_codex_score = 0usize;
                    let mut still_ticks = [0u16; MAX_SLOTS];
                    let mut longest_still_ticks = [0u16; MAX_SLOTS];
                    let mut previous_positions: [Option<Vec2>; MAX_SLOTS] =
                        std::array::from_fn(|i| battle.fighters[i].as_ref().map(|f| f.pos));
                    for _ in 0..(600 * 60) {
                        let start = Instant::now();
                        battle.update(None, 1.0 / 60.0);
                        elapsed_us += start.elapsed().as_micros() as u64;
                        updates += 1;
                        for i in 0..team_size * 2 {
                            if let Some(fighter) = battle.fighters[i].as_ref() {
                                if fighter.hp > 0.0
                                    && previous_positions[i]
                                        .is_some_and(|p| p.distance_squared(fighter.pos) < 0.16)
                                {
                                    still_ticks[i] = still_ticks[i].saturating_add(1);
                                    longest_still_ticks[i] =
                                        longest_still_ticks[i].max(still_ticks[i]);
                                } else {
                                    still_ticks[i] = 0;
                                }
                                previous_positions[i] = Some(fighter.pos);
                            }
                        }
                        for &(owner, target, amount) in &battle.impacts {
                            let victim_on_codex = (target < team_size) == (codex_team == 0);
                            if victim_on_codex && owner == target {
                                codex_self_damage += amount;
                            } else if victim_on_codex && battle.team_of(owner) == codex_team as u8 {
                                codex_friendly_damage += amount;
                            }
                        }
                        for event in &battle.sound_events {
                            if event.kind == SoundKind::Crate
                                && let Some(owner) = event.source
                            {
                                if battle.team_of(owner) == codex_team as u8 {
                                    codex_crate_opens += 1;
                                } else {
                                    neon_crate_opens += 1;
                                }
                            }
                        }
                        for &event in &battle.kill_feed {
                            if !processed_events.insert((
                                event.killer,
                                event.victim,
                                event.time.to_bits(),
                            )) {
                                continue;
                            }
                            let victim_on_codex = (event.victim < team_size) == (codex_team == 0);
                            if event.killer != event.victim {
                                if victim_on_codex {
                                    first_codex_death.get_or_insert(event.time);
                                    first_neon_score.get_or_insert(event.time);
                                    if first_codex_score.is_none() {
                                        deaths_before_first_codex_score += 1;
                                    }
                                } else {
                                    first_codex_score.get_or_insert(event.time);
                                }
                            }
                            if victim_on_codex
                                && matches!(
                                    event.cause,
                                    crate::editor::combat::KillCause::Frag
                                        | crate::editor::combat::KillCause::Incendiary
                                )
                            {
                                codex_explosive_deaths += 1;
                            }
                            if victim_on_codex {
                                match event.cause {
                                    crate::editor::combat::KillCause::Weapon(kind) => {
                                        if let Some((_, count)) = codex_weapon_deaths
                                            .iter_mut()
                                            .find(|(weapon, _)| *weapon == kind)
                                        {
                                            *count += 1;
                                        } else {
                                            codex_weapon_deaths.push((kind, 1));
                                        }
                                    }
                                    crate::editor::combat::KillCause::Melee => {
                                        codex_melee_deaths += 1;
                                    }
                                    _ => {}
                                }
                            }
                            if victim_on_codex && event.killer == event.victim {
                                codex_self_kills += 1;
                            }
                            if victim_on_codex
                                && event.killer != event.victim
                                && battle.team_of(event.killer) == codex_team as u8
                            {
                                codex_friendly_kills += 1;
                            }
                        }
                        if battle.is_finished() {
                            break;
                        }
                    }
                    if let Some(t) = first_codex_score {
                        first_codex_score_seconds += f64::from(t);
                        matches_with_codex_score += 1;
                    } else {
                        codex_no_score_matches += 1;
                    }
                    if std::env::var_os("CODEX_DISCOVERY_DIAG").is_some() {
                        let seen = CODEX_FIRST_SEEN_BY_ID.lock().unwrap();
                        let codex_indices = if codex_team == 0 {
                            0..team_size
                        } else {
                            team_size..team_size * 2
                        };
                        if let Some(first_seen) =
                            codex_indices.filter_map(|i| seen[i]).min_by(f32::total_cmp)
                        {
                            first_codex_discovery_seconds += f64::from(first_seen);
                            matches_with_codex_discovery += 1;
                            if let Some(first_score) = first_codex_score {
                                first_codex_to_score_seconds +=
                                    f64::from((first_score - first_seen).max(0.0));
                                matches_with_codex_discovery_and_score += 1;
                            }
                        }
                    }
                    if let Some(t) = first_neon_score {
                        first_neon_score_seconds += f64::from(t);
                        matches_with_neon_score += 1;
                    }
                    if let Some(t) = first_codex_death {
                        first_codex_death_seconds += f64::from(t);
                        matches_with_codex_death += 1;
                    }
                    total_deaths_before_score += deaths_before_first_codex_score;
                    if deaths_before_first_codex_score >= 2 {
                        matches_with_multiple_deaths_before_score += 1;
                    }
                    if longest_still_ticks[..team_size].iter().any(|&n| n >= 180) {
                        if codex_team == 0 {
                            codex_stationary_matches += 1;
                        } else {
                            neon_stationary_matches += 1;
                        }
                    }
                    if longest_still_ticks[team_size..team_size * 2]
                        .iter()
                        .any(|&n| n >= 180)
                    {
                        if codex_team == 1 {
                            codex_stationary_matches += 1;
                        } else {
                            neon_stationary_matches += 1;
                        }
                    }
                    let ck = u32::from(battle.team_kills(codex_team as u8));
                    let nk = u32::from(battle.team_kills(1 - codex_team as u8));
                    codex_kills += ck;
                    neon_kills += nk;
                    codex_damage += battle.team_damage(codex_team as u8);
                    neon_damage += battle.team_damage(1 - codex_team as u8);
                    codex_deaths += u32::from(battle.team_deaths(codex_team as u8));
                    neon_deaths += u32::from(battle.team_deaths(1 - codex_team as u8));
                    let neon_team = 1 - codex_team as u8;
                    let codex_score = (
                        battle.team_kills(codex_team as u8),
                        battle.team_damage(codex_team as u8),
                        u16::MAX.saturating_sub(battle.team_deaths(codex_team as u8)),
                    );
                    let neon_score = (
                        battle.team_kills(neon_team),
                        battle.team_damage(neon_team),
                        u16::MAX.saturating_sub(battle.team_deaths(neon_team)),
                    );
                    exact_score_ties += usize::from(codex_score == neon_score);
                    if battle.is_finished() {
                        completed_matches += 1;
                        if battle.winning_team() == Some(codex_team as u8) {
                            codex_wins += 1;
                        } else {
                            completed_losses += 1;
                        }
                    } else {
                        timed_out_matches += 1;
                        timeout_score_leads += usize::from(codex_score > neon_score);
                        equal_kill_timeouts += usize::from(codex_score.0 == neon_score.0);
                    }
                }
            }
            let reacquisitions_by_age = *CODEX_REACQUISITIONS_BY_WINDOW.lock().unwrap();
            let lost_sight_movement = *CODEX_LOST_SIGHT_MOVEMENT_BY_MODE.lock().unwrap();
            println!(
                "[TDM {}v{}] mirror_games={} completed_W/L={}/{} completed={} timeouts={} timeout_score_leads={} equal_kill_timeouts={} exact_score_ties={} | Codex_k/d={}/{} K/D={:.2} Neon_k/d={}/{} K/D={:.2} damage_units_codex/neon={}/{} | first_score_sec_codex/neon={:.1}/{:.1} first_codex_death_sec={:.1} first_codex_discovery_sec={} discovery_to_score_sec={} scored_matches={} no_codex_score_matches={} repeat_death_matches_before_first_score={} deaths_before_first_score={} reacquisitions_1_2_2_4_4_6sec={:?} lost_sight_legacy_predictive_blend_combined_active_changed={:?} stationary_3s_matches_codex/neon={}/{} | explosive_deaths={} self/friendly_kills={}/{} self/friendly_HP_damage_units={}/{} weapon_deaths={:?} melee_deaths={} crate_opens={}/{} avg_update_us={:.1}",
                team_size,
                team_size,
                seeds * 2,
                codex_wins,
                completed_losses,
                completed_matches,
                timed_out_matches,
                timeout_score_leads,
                equal_kill_timeouts,
                exact_score_ties,
                codex_kills,
                codex_deaths,
                codex_kills as f32 / codex_deaths.max(1) as f32,
                neon_kills,
                neon_deaths,
                neon_kills as f32 / neon_deaths.max(1) as f32,
                codex_damage,
                neon_damage,
                first_codex_score_seconds / matches_with_codex_score.max(1) as f64,
                first_neon_score_seconds / matches_with_neon_score.max(1) as f64,
                first_codex_death_seconds / matches_with_codex_death.max(1) as f64,
                if matches_with_codex_discovery > 0 {
                    format!(
                        "{:.1}",
                        first_codex_discovery_seconds / matches_with_codex_discovery as f64
                    )
                } else {
                    "n/a".to_owned()
                },
                if matches_with_codex_discovery_and_score > 0 {
                    format!(
                        "{:.1}",
                        first_codex_to_score_seconds
                            / matches_with_codex_discovery_and_score as f64
                    )
                } else {
                    "n/a".to_owned()
                },
                matches_with_codex_score,
                codex_no_score_matches,
                matches_with_multiple_deaths_before_score,
                total_deaths_before_score,
                reacquisitions_by_age,
                lost_sight_movement,
                codex_stationary_matches,
                neon_stationary_matches,
                codex_explosive_deaths,
                codex_self_kills,
                codex_friendly_kills,
                codex_self_damage,
                codex_friendly_damage,
                codex_weapon_deaths,
                codex_melee_deaths,
                codex_crate_opens,
                neon_crate_opens,
                elapsed_us as f64 / updates.max(1) as f64
            );
        }
    }

    #[test]
    fn codex_tdm_preparation_deploys_package_selected_spawns() {
        let (mut battle, _) = team_match(1, 13_111, true);
        battle.enable_prep_phase_for_test(15.0);
        assert_eq!(battle.prep_timer, 15.0);
        assert!(
            battle.fighters[..2]
                .iter()
                .all(|f| f.as_ref().unwrap().hp == 0.0)
        );
        for _ in 0..(3 * 60) {
            battle.update(None, 1.0 / 60.0);
            if battle.prep_timer <= 0.0 {
                break;
            }
        }
        assert_eq!(battle.prep_timer, 0.0);
        assert!(battle.selected_spawn[..2].iter().all(Option::is_some));
        assert!(
            battle.fighters[..2]
                .iter()
                .all(|f| f.as_ref().unwrap().hp > 0.0)
        );
        assert_eq!(battle.team_kills(0), 0);
        assert_eq!(battle.team_kills(1), 0);
        println!(
            "[TDM prep] elapsed_to_deploy_frames<=180 selections={:?} hp={:?}",
            &battle.selected_spawn[..2],
            &battle.fighters[..2]
                .iter()
                .map(|f| f.as_ref().unwrap().hp)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    #[ignore = "release-mode multi-opponent solo TDM benchmark"]
    fn codex_tdm_multi_solo() {
        let seeds = 8usize;
        let mut wins = 0usize;
        let mut kills = 0u32;
        let mut deaths = 0u32;
        let mut damage = 0u32;
        let (tuning, profiles) = crate::bots::sdk::active_tuning_and_profiles();
        for seed_idx in 0..seeds {
            let seed = 11_200 + seed_idx as u64;
            let total = 4usize;
            let (board, spawns) = Board::generate_level(seed, total);
            let mut slots = [Slot::empty(spawns[0]); MAX_SLOTS];
            let codex_slot = seed_idx % total;
            for i in 0..total {
                slots[i] = Slot {
                    role: Role::Author(if i == codex_slot {
                        "Codex-GPT6"
                    } else {
                        "Antigravity-Gemini4Neon"
                    }),
                    weapon: WeaponKind::Carbine,
                    tile: spawns[i],
                    armor: ArmorLevel::Lv1,
                };
            }
            let config = MatchConfig {
                mode: MatchMode::LoadoutDeathmatch,
                target_kills: 10,
                crate_interval: 12,
                crate_count: 3,
                crate_pool: default_crate_pool(),
            };
            let mut rules = MatchRules::default();
            rules.play_mode = PlayMode::TeamDeathmatch;
            rules.team_preset = TeamPreset::Custom;
            rules.teams = std::array::from_fn(|i| if i < total { i as u8 } else { 0 });
            let mut battle =
                Battle::new_with_rules(board, slots, config, rules, seed, &tuning, &profiles);
            for _ in 0..(120 * 60) {
                battle.update(None, 1.0 / 60.0);
                if battle.is_finished() {
                    break;
                }
            }
            let team = codex_slot as u8;
            let own_kills = u32::from(battle.team_kills(team));
            kills += own_kills;
            deaths += u32::from(battle.team_deaths(team));
            damage += battle.team_damage(team);
            wins += usize::from(battle.winning_team() == Some(team));
            println!(
                "[TDM 1v1v1v1 seed {seed}] Codex seat={codex_slot} rank-kills={own_kills} damage={} winner={:?}",
                battle.team_damage(team),
                battle.winning_team()
            );
        }
        println!(
            "[TDM multi-solo summary] wins={wins}/{seeds} kills/deaths={kills}/{deaths} K/D={:.2} damage={damage}",
            kills as f32 / deaths.max(1) as f32
        );
    }

    #[test]
    #[ignore = "release-mode fixed weapon counterprobe in real TDM"]
    fn codex_tdm_weapon_probe() {
        for kind in [
            WeaponKind::Crossbow,
            WeaponKind::Carbine,
            WeaponKind::Shotgun,
            crate::weapon::SMGS[0],
        ] {
            let mut wins = 0usize;
            let mut codex_kills = 0u32;
            let mut neon_kills = 0u32;
            for seed_idx in 0..8u64 {
                let (mut battle, codex_team) = team_match_with_weapon(
                    1,
                    9400 + seed_idx,
                    seed_idx.is_multiple_of(2),
                    Some(kind),
                );
                for _ in 0..(120 * 60) {
                    battle.update(None, 1.0 / 60.0);
                    if battle.is_finished() {
                        break;
                    }
                }
                let own = u32::from(battle.team_kills(codex_team as u8));
                let rival = u32::from(battle.team_kills(1 - codex_team as u8));
                codex_kills += own;
                neon_kills += rival;
                wins += usize::from(battle.winning_team() == Some(codex_team as u8));
            }
            println!(
                "[TDM weapon probe {kind:?}] wins={wins}/8 kills={codex_kills}:{neon_kills} K/D={:.2}",
                codex_kills as f32 / neon_kills.max(1) as f32
            );
        }
    }

    #[test]
    #[ignore = "release-mode registered-bot FFA tournament"]
    fn codex_ffa_tournament() {
        let seeds = 16usize;
        let roster = crate::bots::list_bots_for_mode(MatchMode::LoadoutDeathmatch, false);
        assert!(
            roster.len() >= 2,
            "need Codex plus at least one registered rival"
        );
        let competitors = roster.len().min(MAX_SLOTS);
        let codex_slot = roster[..competitors]
            .iter()
            .position(|name| name.starts_with("Codex-GPT6/"))
            .expect("registered roster must include Codex-GPT6");
        let mut codex_rank_sum = 0usize;
        let mut codex_wins = 0usize;
        let mut codex_top3 = 0usize;
        let mut codex_kills = 0u32;
        let mut codex_deaths = 0u32;
        let mut codex_damage = 0u64;
        let mut rank_sums = [0usize; MAX_SLOTS];
        let mut wins = [0usize; MAX_SLOTS];
        let mut kills = [0u32; MAX_SLOTS];
        let mut deaths = [0u32; MAX_SLOTS];
        let mut damage_units = [0u64; MAX_SLOTS];
        let (tuning, profiles) = crate::bots::sdk::active_tuning_and_profiles();
        println!("[FFA roster] {:?}", &roster[..competitors]);

        for seed_idx in 0..seeds as u64 {
            let seed = 10_800 + seed_idx;
            let (board, spawns) = Board::generate_level(seed, competitors);
            let mut slots = [Slot::empty(spawns[0]); MAX_SLOTS];
            for i in 0..competitors {
                slots[i] = Slot {
                    role: Role::Author(roster[i]),
                    weapon: WeaponKind::Carbine,
                    tile: spawns[i],
                    armor: ArmorLevel::Lv1,
                };
            }
            let config = MatchConfig {
                mode: MatchMode::LoadoutDeathmatch,
                target_kills: 40,
                crate_interval: 12,
                crate_count: 3,
                crate_pool: default_crate_pool(),
            };
            let rules = MatchRules::legacy(&slots, config);
            let mut battle =
                Battle::new_with_rules(board, slots, config, rules, seed, &tuning, &profiles);
            for _ in 0..(180 * 60) {
                battle.update(None, 1.0 / 60.0);
                if battle.is_finished() {
                    break;
                }
            }
            let rankings = battle.rankings();
            let rank = rankings
                .iter()
                .position(|&slot| slot == codex_slot)
                .unwrap_or(competitors - 1)
                + 1;
            for (rank_idx, &slot) in rankings.iter().enumerate() {
                rank_sums[slot] += rank_idx + 1;
                wins[slot] += usize::from(rank_idx == 0);
            }
            for i in 0..competitors {
                kills[i] += u32::from(battle.stats[i].eliminations);
                deaths[i] += u32::from(battle.stats[i].deaths);
                damage_units[i] += u64::from(battle.stats[i].damage);
            }
            codex_rank_sum += rank;
            codex_wins += usize::from(rank == 1);
            codex_top3 += usize::from(rank <= 3);
            codex_kills += u32::from(battle.stats[codex_slot].eliminations);
            codex_deaths += u32::from(battle.stats[codex_slot].deaths);
            codex_damage += u64::from(battle.stats[codex_slot].damage);
            println!(
                "[FFA seed {seed}] Codex rank={rank}/{} kills={} deaths={} damage={}",
                competitors,
                battle.stats[codex_slot].eliminations,
                battle.stats[codex_slot].deaths,
                battle.stats[codex_slot].damage
            );
        }

        println!(
            "[FFA summary] Codex avg_rank={:.2}/{} wins={}/{} top3={}/{} K/D={:.2} kills/deaths={}/{} avg_damage={:.0}",
            codex_rank_sum as f32 / seeds as f32,
            competitors,
            codex_wins,
            seeds,
            codex_top3,
            seeds,
            codex_kills as f32 / codex_deaths.max(1) as f32,
            codex_kills,
            codex_deaths,
            codex_damage as f32 / seeds as f32,
        );
        for (slot, name) in roster[..competitors].iter().enumerate() {
            println!(
                "[FFA bot {name}] avg_rank={:.2}/{} wins={}/{} win_pct={:.1}% K/D={:.2} ({}/{}) avg_damage_units={:.0} avg_damage_HP={:.2}",
                rank_sums[slot] as f32 / seeds as f32,
                competitors,
                wins[slot],
                seeds,
                wins[slot] as f32 * 100.0 / seeds as f32,
                kills[slot] as f32 / deaths[slot].max(1) as f32,
                kills[slot],
                deaths[slot],
                damage_units[slot] as f64 / seeds as f64,
                damage_units[slot] as f64
                    / seeds as f64
                    / f64::from(crate::weapon::HEALTH_UNITS_PER_POINT),
            );
        }
    }

    #[test]
    #[ignore = "release-mode all-roster team TDM brawl"]
    fn codex_full_roster_true_tdm_brawl() {
        let seeds = 6usize;
        let roster = crate::bots::list_bots_for_mode(MatchMode::LoadoutDeathmatch, false);
        let competitors = roster.len().min(MAX_SLOTS);
        assert!(
            competitors >= 6,
            "full roster must contain at least six bots"
        );
        let teams = competitors.div_ceil(3);
        let mut wins = vec![0usize; teams];
        let mut timed_out = 0usize;
        let mut timeout_score_leads = vec![0usize; teams];
        let mut kills = vec![0u32; teams];
        let mut deaths = vec![0u32; teams];
        let mut damage_units = vec![0u64; teams];
        let (tuning, profiles) = crate::bots::sdk::active_tuning_and_profiles();
        println!("[TDM brawl roster] {:?}", &roster[..competitors]);
        for seed_idx in 0..seeds as u64 {
            let seed = 12_400 + seed_idx;
            let (board, spawns) = Board::generate_level(seed, competitors);
            let mut slots = [Slot::empty(spawns[0]); MAX_SLOTS];
            let codex_slot = roster[..competitors]
                .iter()
                .position(|name| name.starts_with("Codex-GPT6/"));
            for i in 0..competitors {
                slots[i] = Slot {
                    role: Role::Author(roster[i]),
                    weapon: WeaponKind::Carbine,
                    tile: spawns[i],
                    armor: ArmorLevel::Lv1,
                };
            }
            let config = MatchConfig {
                mode: MatchMode::LoadoutDeathmatch,
                target_kills: 30,
                crate_interval: 12,
                crate_count: 3,
                crate_pool: default_crate_pool(),
            };
            let mut rules = MatchRules::default();
            rules.play_mode = PlayMode::TeamDeathmatch;
            rules.team_preset = TeamPreset::Custom;
            rules.teams = std::array::from_fn(|i| if i < competitors { (i / 3) as u8 } else { 0 });
            let mut battle =
                Battle::new_with_rules(board, slots, config, rules, seed, &tuning, &profiles);
            for _ in 0..(600 * 60) {
                battle.update(None, 1.0 / 60.0);
                if battle.is_finished() {
                    break;
                }
            }
            let winning = battle.winning_team().unwrap_or(0) as usize;
            if battle.is_finished() {
                wins[winning] += 1;
            } else {
                timed_out += 1;
                timeout_score_leads[winning] += 1;
            }
            let codex_team = codex_slot.map(|i| i / 3);
            let mut line = format!(
                "[TDM brawl seed {seed}] completed={} timeout_score_lead_team={winning}",
                battle.is_finished()
            );
            for team in 0..teams {
                let team_id = team as u8;
                let team_kills = u32::from(battle.team_kills(team_id));
                let team_deaths = u32::from(battle.team_deaths(team_id));
                let team_damage = u64::from(battle.team_damage(team_id));
                kills[team] += team_kills;
                deaths[team] += team_deaths;
                damage_units[team] += team_damage;
                line.push_str(&format!(
                    " team{team}={team_kills}/{team_deaths}/dmg{team_damage}"
                ));
            }
            line.push_str(&format!(" codex_team={codex_team:?}"));
            println!("{line}");
        }
        for team in 0..teams {
            println!(
                "[TDM brawl team {team}] completed_wins={}/{} all_games={} timeouts={} timeout_score_leads={} win_pct_of_completed={:.1}% kills/deaths={}/{} K/D={:.2} avg_damage_HP={:.2}",
                wins[team],
                seeds - timed_out,
                seeds,
                timed_out,
                timeout_score_leads[team],
                wins[team] as f32 * 100.0 / (seeds - timed_out).max(1) as f32,
                kills[team],
                deaths[team],
                kills[team] as f32 / deaths[team].max(1) as f32,
                damage_units[team] as f64
                    / seeds as f64
                    / f64::from(crate::weapon::HEALTH_UNITS_PER_POINT)
            );
        }
    }

    #[test]
    #[ignore = "release-mode XL 28-player performance benchmark"]
    fn codex_xl_28_player_performance() {
        let total = 28usize;
        let (board, spawns) = Board::generate_level(9901, total);
        assert_eq!(board.side(), 80);
        let mut slots = [Slot::empty(spawns[0]); MAX_SLOTS];
        for i in 0..total {
            slots[i] = Slot {
                role: Role::Author("Codex-GPT6"),
                weapon: WeaponKind::Carbine,
                tile: spawns[i],
                armor: ArmorLevel::Lv1,
            };
        }
        let config = MatchConfig {
            mode: MatchMode::LoadoutDeathmatch,
            target_kills: 999,
            ..MatchConfig::default()
        };
        let mut rules = MatchRules::default();
        rules.play_mode = PlayMode::TeamDeathmatch;
        rules.team_preset = TeamPreset::Custom;
        rules.teams = std::array::from_fn(|i| (i % 2) as u8);
        let (tuning, profiles) = crate::bots::sdk::active_tuning_and_profiles();
        let mut battle =
            Battle::new_with_rules(board, slots, config, rules, 9901, &tuning, &profiles);
        let mut total_us = 0u64;
        let samples = 600u64;
        for _ in 0..samples {
            let start = Instant::now();
            battle.update(None, 1.0 / 60.0);
            total_us += start.elapsed().as_micros() as u64;
        }
        println!(
            "[XL 80x80 / 28 Codex] avg_update={:.1}us avg_bot_tick={:.1}us samples={samples}",
            total_us as f64 / samples as f64,
            total_us as f64 / samples as f64 / total as f64
        );
    }
}

impl BotController for CodexBot {
    fn sdk_version(&self) -> u32 {
        SDK_VERSION
    }

    fn name(&self) -> &'static str {
        match self.mode {
            CodexMode::Elim => "Codex-GPT6/elim",
            CodexMode::Loot => "Codex-GPT6/loot",
            CodexMode::Loadout => "Codex-GPT6/loadout",
        }
    }

    fn choose_initial_weapon(
        &self,
        board: &Board,
        _mode: MatchMode,
        available: &[WeaponKind],
        fallback: WeaponKind,
    ) -> WeaponKind {
        self.best_weapon_in(board, available, fallback)
    }

    fn choose_initial_throwable(&self, _board: &Board, mode: MatchMode) -> Option<GrenadeKind> {
        match mode {
            MatchMode::Elimination => Some(GrenadeKind::Smoke),
            MatchMode::LoadoutDeathmatch => Some(GrenadeKind::Frag),
            MatchMode::LootDeathmatch => None,
        }
    }

    fn choose_respawn_weapon(
        &self,
        _level: Level,
        board: &Board,
        fallback: WeaponKind,
        _stats: &[MatchStats; MAX_SLOTS],
    ) -> WeaponKind {
        let weapons = skirmish_weapons();
        self.best_weapon_in(board, &weapons, fallback)
    }

    fn choose_tdm_respawn_weapon(
        &self,
        _level: Level,
        board: &Board,
        unlocked: &[WeaponKind],
        teammate_weapons: &[WeaponKind],
        fallback: WeaponKind,
        _stats: &[MatchStats; MAX_SLOTS],
    ) -> WeaponKind {
        let density = board.density() as f32 / 100.0;
        // Use stable lane roles in Solo/Duo/Squad instead of having every
        // teammate select the same paper-DPS winner. Fast rifles hold lanes;
        // mobile SMGs take the close flank. All candidates remain spec-scored.
        let team_size = teammate_weapons.len() + 1;
        let member = self.id % team_size;
        let preferred_class = if team_size == 1 || member % 2 == 0 {
            WeaponClass::Smg
        } else {
            WeaponClass::Rifle
        };
        if let Some(kind) = unlocked
            .iter()
            .copied()
            .filter(|&kind| {
                let spec = weapon_spec(kind);
                !spec.is_melee && !spec.is_sidearm && spec.class == preferred_class
            })
            .max_by(|&a, &b| {
                score_weapon(weapon_spec(a), density, None, self.mode).total_cmp(&score_weapon(
                    weapon_spec(b),
                    density,
                    None,
                    self.mode,
                ))
            })
        {
            return kind;
        }
        unlocked
            .iter()
            .copied()
            .max_by(|&a, &b| {
                score_weapon(weapon_spec(a), density, None, self.mode).total_cmp(&score_weapon(
                    weapon_spec(b),
                    density,
                    None,
                    self.mode,
                ))
            })
            .unwrap_or(fallback)
    }

    fn choose_opening_spawn_point(
        &mut self,
        board: &Board,
        spawn_points: &[IVec2],
        ally_choices: &[usize],
        weapon: WeaponKind,
    ) -> usize {
        if spawn_points.is_empty() {
            return 0;
        }
        let density = board.density() as f32 / 100.0;
        let spec = weapon_spec(weapon);
        let center_pt = Vec2::splat(board.size() * 0.5);
        spawn_points
            .iter()
            .enumerate()
            .filter(|(_, tile)| !board.wall(**tile))
            .max_by(|(ia, a), (ib, b)| {
                let score = |idx: usize, tile: IVec2| {
                    let p = center(tile);
                    let cover = [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y]
                        .into_iter()
                        .filter(|d| board.cell_kind(tile + *d).is_obstacle())
                        .count() as f32;
                    let center_push = 1.0 - (p.distance(center_pt) / board.size().max(1.0));
                    let weapon_lane = if spec.range >= 600.0 {
                        center_push * 0.7 + (1.0 - density) * 0.2
                    } else if spec.pellets > 1 {
                        density * 0.65
                    } else {
                        center_push * 0.35
                    };
                    let ally_spacing = ally_choices
                        .iter()
                        .filter_map(|&ally_idx| spawn_points.get(ally_idx))
                        .map(|&ally| {
                            let d = center(tile).distance(center(ally));
                            -((d - 72.0).abs() * 0.055) - if d < 34.0 { 3.0 } else { 0.0 }
                        })
                        .max_by(f32::total_cmp)
                        .unwrap_or(0.0);
                    let duplicate = if ally_choices.contains(&idx) {
                        -24.0
                    } else {
                        0.0
                    };
                    cover * 0.85 + weapon_lane + ally_spacing + duplicate
                };
                score(*ia, **a).total_cmp(&score(*ib, **b))
            })
            .map_or_else(
                || default_opening_spawn_choice(board, spawn_points, ally_choices, weapon),
                |(idx, _)| idx,
            )
    }

    fn choose_respawn_throwable(
        &self,
        board: &Board,
        _mode: MatchMode,
        _fallback: GrenadeKind,
    ) -> GrenadeKind {
        let density = board.density();
        match (self.id % 3, density >= 26) {
            (0, true) => GrenadeKind::Incendiary,
            (0, false) => GrenadeKind::Frag,
            (1, _) => GrenadeKind::Smoke,
            (2, true) => GrenadeKind::Frag,
            (2, false) => GrenadeKind::Incendiary,
            _ => GrenadeKind::Frag,
        }
    }

    fn choose_shop_purchases(
        &mut self,
        board: &Board,
        shop: ShopSnapshot,
    ) -> Option<Vec<ShopItem>> {
        let mut gold = shop.gold;
        let mut buys = Vec::new();
        let mut cur_weapon = shop.owned_weapon;
        let density = board.density() as f32 / 100.0;

        if cur_weapon == WeaponKind::Pistol || cur_weapon == WeaponKind::Dagger {
            let mut candidates: Vec<(f32, u32, WeaponKind)> = available_weapon_specs()
                .into_iter()
                .filter(|spec| !spec.is_sidearm && !spec.is_melee)
                .filter_map(|spec| {
                    let price = shop_price(ShopItem::Weapon(spec.kind));
                    (price > 0 && price <= gold).then(|| {
                        (
                            score_weapon(spec, density, None, self.mode),
                            price,
                            spec.kind,
                        )
                    })
                })
                .collect();
            candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
            if let Some(&(_, price, kind)) = candidates.first() {
                gold -= price;
                cur_weapon = kind;
                buys.push(ShopItem::Weapon(kind));
            }
        }

        for lv in [ArmorLevel::Lv3, ArmorLevel::Lv2, ArmorLevel::Lv1] {
            if lv.tier() > shop.pending_armor.tier() {
                let p = shop_price(ShopItem::Armor(lv));
                if p <= gold {
                    gold -= p;
                    buys.push(ShopItem::Armor(lv));
                    break;
                }
            }
        }

        if shop.pending_throwable.is_none() {
            let throw_order = if board.density() >= 26 {
                [
                    GrenadeKind::Incendiary,
                    GrenadeKind::Frag,
                    GrenadeKind::Smoke,
                ]
            } else {
                [
                    GrenadeKind::Frag,
                    GrenadeKind::Smoke,
                    GrenadeKind::Incendiary,
                ]
            };
            for g in throw_order {
                let p = shop_price(ShopItem::Throwable(g));
                if p <= gold {
                    gold -= p;
                    buys.push(ShopItem::Throwable(g));
                    break;
                }
            }
        }

        let ammo_p = shop_price(ShopItem::Ammo);
        if AmmoCaliber::for_weapon(cur_weapon).is_some()
            && shop.pending_ammo_packs == 0
            && ammo_p <= gold
        {
            buys.push(ShopItem::Ammo);
        }

        Some(buys)
    }

    fn on_team_message(&mut self, msg: TeamMessage) {
        self.ingest_team_msg(msg);
    }

    fn on_sound(&mut self, _level: Level, self_pos: Vec2, event: SoundEvent, time: f32) {
        self.brain.on_sound(self.level, self_pos, event, time);
        if matches!(
            event.kind,
            SoundKind::Gunshot | SoundKind::HeavyShot | SoundKind::Explosion | SoundKind::Crate
        ) && event.pos.distance(self_pos) <= event.loudness
        {
            self.last_sound_pos = Some((event.pos, time));
        }
    }

    fn on_hit(&mut self, from_dir: Vec2, time: f32) {
        self.brain.on_hit(from_dir, time);
    }

    fn on_kill_event(
        &mut self,
        self_id: usize,
        killer: usize,
        victim: usize,
        killer_weapon: WeaponKind,
    ) {
        self.brain
            .on_kill_event(self_id, killer, victim, killer_weapon);
    }

    fn on_respawn(&mut self, spawn: Vec2) {
        self.brain.on_respawn(spawn);
        self.swap_cooldown = 0.0;
        self.last_enemy_pos = None;
        self.last_enemy_velocity = Vec2::ZERO;
        self.last_enemy_seen = -100.0;
        self.last_sound_pos = None;
        self.active_order = None;
        self.ally_loot_drop = None;
        self.focus_target = None;
        self.pending_order_reply = None;
        self.cached_goal = ivec2(-1, -1);
    }

    fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
        self.swap_cooldown = (self.swap_cooldown - obs.dt).max(0.0);
        for &msg in obs.team_messages {
            self.ingest_team_msg(msg);
        }
        if let Some(nearest) = obs.visible_enemies.iter().min_by(|a, b| {
            a.pos
                .distance_squared(obs.pos)
                .total_cmp(&b.pos.distance_squared(obs.pos))
        }) {
            #[cfg(test)]
            if std::env::var_os("CODEX_DISCOVERY_DIAG").is_some() {
                let unseen_age = obs.time - self.last_enemy_seen;
                let bucket = if (1.0..2.0).contains(&unseen_age) {
                    Some(0)
                } else if (2.0..4.0).contains(&unseen_age) {
                    Some(1)
                } else if (4.0..=6.0).contains(&unseen_age) {
                    Some(2)
                } else {
                    None
                };
                if let Some(bucket) = bucket {
                    CODEX_REACQUISITIONS_BY_WINDOW.lock().unwrap()[bucket] += 1;
                }
            }
            self.last_enemy_pos = Some(nearest.pos);
            self.last_enemy_velocity = nearest.velocity;
            self.last_enemy_seen = obs.time;
        }
        #[cfg(test)]
        if !obs.visible_enemies.is_empty()
            && std::env::var_os("CODEX_DISCOVERY_DIAG").is_some()
            && let Some(first_seen) = CODEX_FIRST_SEEN_BY_ID.lock().unwrap().get_mut(self.id)
            && first_seen.is_none()
        {
            *first_seen = Some(obs.time);
        }

        let mut input = self.brain.drive(obs);
        #[cfg(test)]
        let sdk_navigation = self.brain.navigation();
        #[cfg(test)]
        let sdk_movement = input.movement;
        let density = obs.board.density() as f32 / 100.0;

        // Close the gap on a slow, one-shot bolt. Its long flight gives a
        // mobile target ample time to change lanes, so keep the fight inside
        // its comfortable mid-range while preserving lateral movement.
        if let Some(enemy) = obs
            .visible_enemies
            .iter()
            .filter(|e| !e.invuln)
            .min_by(|a, b| {
                a.pos
                    .distance_squared(obs.pos)
                    .total_cmp(&b.pos.distance_squared(obs.pos))
            })
        {
            let rival = weapon_spec(enemy.weapon);
            let to_enemy = enemy.pos - obs.pos;
            let dist = to_enemy.length();
            if rival.damage_per_shot >= 14.0
                && rival.projectile_speed < 600.0
                && dist > 112.0
                && has_los(obs.board, obs.pos, enemy.pos, obs.lift > 0.0)
            {
                let dir = to_enemy.normalize_or_zero();
                let side = dir.perp();
                input.movement = if dist > 165.0 {
                    (dir * 0.72 + side * 0.28).normalize_or_zero()
                } else {
                    (dir * 0.28 + side * 0.72).normalize_or_zero()
                };
                input.run = dist > 175.0 && obs.hp >= 6.0;
            }
        }

        // Break the opponent's aim line when an exposed rival has actually
        // acquired us. This is a lateral walk by default; high-burst threats
        // justify a short jump when the jump timer permits it.
        if let Some(threat) = obs
            .visible_enemies
            .iter()
            .filter(|e| !e.invuln && e.aiming)
            .min_by(|a, b| {
                a.pos
                    .distance_squared(obs.pos)
                    .total_cmp(&b.pos.distance_squared(obs.pos))
            })
        {
            let to_self = (obs.pos - threat.pos).normalize_or_zero();
            let dist = obs.pos.distance(threat.pos);
            if dist <= weapon_spec(threat.weapon).range && threat.facing.dot(to_self) > 0.86 {
                let side = (obs.pos - threat.pos).perp().normalize_or_zero();
                let phase = (obs.time * 2.6 + self.id as f32 * 0.73).floor() as i32;
                let first = if phase % 2 == 0 { side } else { -side };
                let first_probe = obs.board.move_body(obs.pos, first * 20.0);
                let second_probe = obs.board.move_body(obs.pos, -first * 20.0);
                let dodge = if first_probe.distance_squared(obs.pos) >= 36.0 {
                    first
                } else if second_probe.distance_squared(obs.pos) >= 36.0 {
                    -first
                } else {
                    Vec2::ZERO
                };
                if dodge != Vec2::ZERO {
                    input.movement = dodge;
                    input.run = obs.hp < 5.8 || obs.reloading;
                    let bursty = weapon_spec(threat.weapon).damage_per_shot >= 14.0
                        || weapon_spec(threat.weapon).pellets > 1;
                    if bursty && obs.jump_cooldown <= 0.0 && obs.lift <= 0.0 {
                        input.jump = true;
                    }
                }
            }
        }

        // A friendly body absorbs its team's bullets. Move off the firing axis
        // while keeping the target aim, which creates a second shooting lane.
        if input.held && !obs.teammates.is_empty() {
            let aim = input.aim.normalize_or_zero();
            if aim != Vec2::ZERO {
                let lane_len = obs.range.min(360.0).max(48.0);
                let lane_end = obs.pos + aim * lane_len;
                let blocked = obs.teammates.iter().any(|mate| {
                    let lane = lane_end - obs.pos;
                    let t = ((mate.pos - obs.pos).dot(lane) / lane.length_squared().max(1.0))
                        .clamp(0.0, 1.0);
                    let nearest = obs.pos + lane * t;
                    t > 0.04 && t < 0.92 && nearest.distance_squared(mate.pos) < 26.0 * 26.0
                });
                if blocked {
                    let side = aim.perp();
                    let left = obs.pos + side * 38.0;
                    let right = obs.pos - side * 38.0;
                    let left_ok = !obs.board.wall(cell(left));
                    let right_ok = !obs.board.wall(cell(right));
                    let offset = match (left_ok, right_ok) {
                        (true, false) => side,
                        (false, true) => -side,
                        _ if obs.id.is_multiple_of(2) => side,
                        _ => -side,
                    };
                    input.movement = (input.movement * 0.35 + offset * 0.9).normalize_or_zero();
                    input.run = false;
                }
            }
        }

        let (interact_now, nearby_loot) = self.want_interact(obs, density);
        if interact_now {
            input.interact = true;
        } else if let Some(goal) = nearby_loot
            && input.movement.length_squared() < 0.05
        {
            input.movement = self.step_toward_world(obs.board, obs.board_version, obs.pos, goal);
        }

        // Priority 1: Pick up teammate-shared weapon/gear pinged via LootDrop.
        if let Some((drop_pos, drop_t)) = self.ally_loot_drop {
            if obs.time - drop_t > 6.5 {
                self.ally_loot_drop = None;
            } else if obs.visible_enemies.is_empty() && obs.hp >= 5.0 {
                let d = obs.pos.distance(drop_pos);
                if d <= INTERACT_RADIUS {
                    input.interact = true;
                    self.ally_loot_drop = None;
                } else {
                    input.movement =
                        self.step_toward_world(obs.board, obs.board_version, obs.pos, drop_pos);
                    input.run = d > 36.0;
                }
            }
        }

        // Priority 2: Share spare better weapon with under-equipped teammate.
        if input.drop_item.is_none()
            && self.ally_loot_drop.is_none()
            && let Some((move_dir, drop_act, share_pkt)) = self.try_share_spare_gear(obs, density)
        {
            if let Some(act) = drop_act {
                input.drop_item = Some(act);
            } else if move_dir != Vec2::ZERO {
                input.movement = move_dir;
                input.run = true;
            }
            if let Some(pkt) = share_pkt {
                input.team_message = Some(pkt);
            }
        }

        // Priority 3: Execute direct leader assignment (Flank / Suppress / Loot) when no enemy in immediate duel.
        if let Some((sig, order_pos, _, order_t)) = self.active_order {
            if obs.time - order_t > 4.5 {
                self.active_order = None;
            } else if obs.visible_enemies.is_empty() && obs.hp >= 5.5 && input.drop_item.is_none() {
                let d = obs.pos.distance(order_pos);
                if d > 22.0 {
                    input.movement =
                        self.step_toward_world(obs.board, obs.board_version, obs.pos, order_pos);
                    input.run = obs.hp >= 7.0 && d > 48.0;
                    if d < 120.0 {
                        input.aim = (order_pos - obs.pos).normalize_or_zero();
                    }
                } else if sig == TeamSignal::AssignLoot {
                    input.interact = true;
                    self.active_order = None;
                }
            }
        }

        // Focus fire on leader's FocusTarget if visible with clean LOS.
        if let Some((ft_id, _, ft_t)) = self.focus_target {
            if obs.time - ft_t > 3.5 {
                self.focus_target = None;
            } else if let Some(fe) = obs
                .visible_enemies
                .iter()
                .find(|e| e.id == ft_id && !e.invuln)
                && obs.pos.distance(fe.pos) <= obs.range
                && has_los(obs.board, obs.pos, fe.pos, obs.lift > 0.0)
            {
                let to_fe = (fe.pos + fe.velocity * 0.08 - obs.pos).normalize_or_zero();
                if to_fe != Vec2::ZERO {
                    input.aim = to_fe;
                }
            }
        }

        // In free-for-all, favor a visible, finishable target to convert
        // existing damage into eliminations and score rank.
        if obs.team_state.play_mode == PlayMode::Legacy {
            if let Some(target) = obs
                .visible_enemies
                .iter()
                .filter(|e| !e.invuln && obs.pos.distance(e.pos) <= obs.range)
                .filter(|e| has_los(obs.board, obs.pos, e.pos, obs.lift > 0.0))
                .min_by(|a, b| a.hp.total_cmp(&b.hp))
            {
                let aim = (target.pos + target.velocity * 0.08 - obs.pos).normalize_or_zero();
                if aim != Vec2::ZERO {
                    input.aim = aim;
                }
            }
        }

        // Duo/Squad anti-cluster separation + buddy cohesion.
        if obs.team_state.team_size >= 2 && !obs.teammates.is_empty() {
            if let Some(too_close) = obs
                .teammates
                .iter()
                .find(|t| t.pos.distance(obs.pos) < 42.0)
            {
                let away = (obs.pos - too_close.pos).normalize_or_zero();
                if away != Vec2::ZERO {
                    input.movement = (input.movement + away * 0.65).normalize_or_zero();
                }
            } else if obs.visible_enemies.is_empty()
                && self.active_order.is_none()
                && self.ally_loot_drop.is_none()
                && obs.hp >= 6.5
            {
                let anchor = obs.teammates.iter().min_by_key(|t| t.id);
                if let Some(mate) = anchor
                    && obs.pos.distance(mate.pos) > 175.0
                {
                    input.movement =
                        self.step_toward_world(obs.board, obs.board_version, obs.pos, mate.pos);
                    input.run = obs.pos.distance(mate.pos) > 210.0;
                }
            }
        } else if obs.team_state.team_size == 1
            && obs.visible_enemies.is_empty()
            && obs.hp >= 7.5
            && let Some((snd_pos, snd_t)) = self.last_sound_pos
            && obs.time - snd_t <= 2.6
            && obs.pos.distance(snd_pos) > 48.0
        {
            // Solo aggressive third-partying toward fresh gunshots/crates.
            input.movement = self.step_toward_world(obs.board, obs.board_version, obs.pos, snd_pos);
            input.run = true;
        }

        // A teammate's FocusTarget packet carries a recent last-seen position.
        // Follow it only after our own sight is lost and only when the SDK's
        // chosen route is not already converging on that point.
        #[cfg(test)]
        let team_target_pursuit = std::env::var_os("CODEX_TEAM_TARGET_PURSUIT").is_some();
        #[cfg(not(test))]
        let team_target_pursuit = true;
        if team_target_pursuit
            && obs.team_state.play_mode == PlayMode::TeamDeathmatch
            && obs.team_state.team_size == 2
            && obs.visible_enemies.is_empty()
            && obs.hp >= 5.2
            && self.active_order.is_none()
            && self.ally_loot_drop.is_none()
            && input.drop_item.is_none()
            && obs
                .visible_crates
                .iter()
                .all(|c| obs.pos.distance(c.pos) > 260.0)
            && let Some((_, target_pos, target_t)) = self.focus_target
            && obs.time - target_t <= 2.2
        {
            let to_target = target_pos - obs.pos;
            let distance = to_target.length();
            let target_dir = to_target.normalize_or_zero();
            if distance > 64.0 && input.movement.normalize_or_zero().dot(target_dir) < 0.55 {
                input.movement =
                    self.step_toward_world(obs.board, obs.board_version, obs.pos, target_pos);
                input.run = distance > 125.0;
            }
        }

        // After a clean fight, convert visible team crates into durable armor
        // upgrades instead of crossing the map while remaining at Lv1 armor.
        if obs.team_state.play_mode == PlayMode::TeamDeathmatch
            && obs.visible_enemies.is_empty()
            && obs.hp >= 6.0
            && (obs.armor.level.tier() < ArmorLevel::Lv2.tier() || obs.throwable.is_none())
            && let Some(crate_info) = obs.visible_crates.iter().min_by(|a, b| {
                a.pos
                    .distance_squared(obs.pos)
                    .total_cmp(&b.pos.distance_squared(obs.pos))
            })
        {
            let d = obs.pos.distance(crate_info.pos);
            if d <= INTERACT_RADIUS {
                input.interact = true;
            } else if d <= 260.0 {
                input.movement =
                    self.step_toward_world(obs.board, obs.board_version, obs.pos, crate_info.pos);
                input.run = d > 115.0;
            }
        }

        // Disengage a losing low-health trade early enough to reach the five
        // second regeneration window. Keep firing when the opponent is also low.
        if obs.team_state.play_mode == PlayMode::TeamDeathmatch
            && obs.hp <= 4.7
            && obs.time - obs.last_hurt <= 1.35
            && let Some(enemy) = obs
                .visible_enemies
                .iter()
                .filter(|e| !e.invuln)
                .min_by(|a, b| {
                    a.pos
                        .distance_squared(obs.pos)
                        .total_cmp(&b.pos.distance_squared(obs.pos))
                })
            && enemy.hp > 3.3
            && obs.pos.distance(enemy.pos) > 48.0
        {
            let away = (obs.pos - enemy.pos).normalize_or_zero();
            let next = obs.pos + away * 44.0;
            if !obs.board.wall(cell(next)) {
                input.movement = away;
                input.run = true;
                input.ads = false;
            }
        }

        // Reacquire pressure from a recently seen enemy after line of sight breaks.
        // The SDK's last-seen memory was previously used only for grenade throws,
        // leaving loadout bots to resume crate seeking while a known rival was nearby.
        if obs.team_state.play_mode == PlayMode::TeamDeathmatch
            && obs.team_state.team_size == 1
            && obs.visible_enemies.is_empty()
            && obs.hp >= 5.2
            && (1.0..=6.0).contains(&(obs.time - self.last_enemy_seen))
            && let Some(last_pos) = self.last_enemy_pos
        {
            let age = obs.time - self.last_enemy_seen;
            #[cfg(test)]
            let pursuit_mode =
                std::env::var("CODEX_LOST_SIGHT_MODE").unwrap_or_else(|_| "legacy".to_owned());
            #[cfg(not(test))]
            let pursuit_mode = "blend";
            if pursuit_mode != "off" {
                // A remembered coordinate is a measurement, not a current
                // target. The prediction ablation extrapolates it briefly
                // with damped velocity; production keeps the SDK direction
                // and applies only a bounded bias toward the last contact.
                let horizon = age.min(0.85);
                let predicted = if pursuit_mode == "predictive"
                    || pursuit_mode == "predictive_blend"
                {
                    let damped_horizon = horizon * (1.0 - 0.28 * horizon).max(0.35);
                    let lead = (self.last_enemy_velocity * damped_horizon).clamp_length_max(72.0);
                    obs.board.move_body(last_pos, lead)
                } else {
                    last_pos
                };
                let distance = obs.pos.distance(predicted);
                if distance > 64.0 {
                    #[cfg(test)]
                    let sdk_movement_before_pursuit = input.movement;
                    let pursuit =
                        self.step_toward_world(obs.board, obs.board_version, obs.pos, predicted);
                    if pursuit_mode == "blend" || pursuit_mode == "predictive_blend" {
                        // Keep a strong SDK decision (for a pickup, cover, or
                        // route waypoint) and bend it toward the last contact
                        // only when it is not already closing the angle.
                        let sdk_dir = input.movement.normalize_or_zero();
                        let route_dir = pursuit.normalize_or_zero();
                        if sdk_dir == Vec2::ZERO {
                            input.movement = route_dir;
                        } else if sdk_dir.dot(route_dir) < 0.72 {
                            let pursuit_weight = if pursuit_mode == "blend" { 0.38 } else { 0.52 };
                            input.movement = (sdk_dir * (1.0 - pursuit_weight)
                                + route_dir * pursuit_weight)
                                .normalize_or_zero();
                        }
                        input.run |= distance > 150.0;
                    } else {
                        input.movement = pursuit;
                        input.run = distance > 135.0;
                    }
                    #[cfg(test)]
                    if std::env::var_os("CODEX_DISCOVERY_DIAG").is_some() {
                        let mode_index = match pursuit_mode.as_str() {
                            "legacy" => 0,
                            "predictive" => 1,
                            "blend" => 2,
                            "predictive_blend" => 3,
                            _ => 0,
                        };
                        let mut counts = CODEX_LOST_SIGHT_MOVEMENT_BY_MODE.lock().unwrap();
                        counts[mode_index][0] += 1;
                        if sdk_movement_before_pursuit
                            .normalize_or_zero()
                            .dot(input.movement.normalize_or_zero())
                            < 0.995
                        {
                            counts[mode_index][1] += 1;
                        }
                    }
                }
            }
        }

        if let Some(slot_idx) = self.pick_switch_slot(obs, density) {
            input.switch_slot = Some(slot_idx);
            self.swap_cooldown = 1.0;
        }

        if let Some(throw_req) = self.try_tactical_throw(obs) {
            input.throw_grenade = Some(throw_req);
        }

        // Squad Leader direct tactical commands & callout ack.
        if let Some(order_pkt) = self.issue_leader_orders(obs, density) {
            input.team_message = Some(order_pkt);
        } else if input.team_message.is_none() {
            if obs.time - self.last_callout_time >= 0.55
                && let Some((sig, pos, sent_at)) = self.pending_order_reply.take()
                && obs.time - sent_at <= 2.5
            {
                self.last_callout_time = obs.time;
                let decline = (obs.hp < 4.2
                    && matches!(
                        sig,
                        TeamSignal::EnemySpotted
                            | TeamSignal::FocusTarget
                            | TeamSignal::PushZone
                            | TeamSignal::AssignFlank
                            | TeamSignal::AssignSuppress
                    ))
                    || (obs.ammo.is_some_and(|(cur, _)| cur <= 1)
                        && !obs.visible_enemies.is_empty())
                    || (matches!(sig, TeamSignal::NeedBackup | TeamSignal::Regroup)
                        && pos.is_some_and(|p| p.distance(obs.pos) > 340.0)
                        && obs
                            .visible_enemies
                            .iter()
                            .any(|e| e.pos.distance(obs.pos) < 120.0))
                    || (matches!(sig, TeamSignal::LootDrop | TeamSignal::AssignLoot)
                        && pos.is_some_and(|p| p.distance(obs.pos) > 260.0)
                        && obs.armor.level.tier() >= 2);
                if decline {
                    self.active_order = None;
                    if matches!(sig, TeamSignal::LootDrop | TeamSignal::AssignLoot) {
                        self.ally_loot_drop = None;
                    }
                }
                input.team_message = Some(TeamPacket::quick(
                    if decline {
                        TeamSignal::DeclineOrder
                    } else {
                        TeamSignal::AckOrder
                    },
                    None,
                    None,
                ));
            } else if !obs.teammates.is_empty()
                && obs.time - self.last_callout_time >= 1.25
                && let Some(e) = obs.visible_enemies.first()
            {
                self.last_callout_time = obs.time;
                input.team_message = Some(TeamPacket::quick(
                    TeamSignal::EnemySpotted,
                    Some(e.pos),
                    Some(e.id),
                ));
            }
        }

        if obs.team_state.play_mode == PlayMode::ControlPoint {
            if obs.team_state.my_team_score < obs.team_state.enemy_top_score
                && obs.visible_enemies.is_empty()
                && obs.hp >= 6.5
                && input.movement != Vec2::ZERO
                && !input.ads
            {
                input.run = true;
            }
        } else {
            match self.mode {
                CodexMode::Elim => {
                    if obs.hp < 7.2
                        && obs.standing.alive_fighters > 2
                        && obs.visible_enemies.is_empty()
                    {
                        input.run = false;
                    }
                }
                CodexMode::Loot | CodexMode::Loadout => {
                    if obs.standing.rank > 1
                        && obs.standing.kills < obs.standing.leader_kills
                        && obs.visible_enemies.is_empty()
                        && obs.hp >= 7.5
                        && input.movement != Vec2::ZERO
                        && !input.ads
                    {
                        input.run = true;
                    }
                }
            }
        }

        // This must stay last: pursuit, pickups, or automatic brain choices
        // above can all replace movement after the SDK's first decision.
        #[cfg(test)]
        let before_safety_movement = input.movement;
        avoid_visible_explosive_hazards(obs, &mut input);
        #[cfg(test)]
        if std::env::var_os("CODEX_DRIVE_TRACE").is_some()
            && self.id == 0
            && obs.team_state.my_team == 0
            && (obs.time * 2.0).round() as i32 != ((obs.time - obs.dt) * 2.0).round() as i32
        {
            let visible: Vec<_> = obs
                .visible_enemies
                .iter()
                .map(|e| (e.id, (e.pos - obs.pos).round().as_ivec2(), e.hp))
                .collect();
            let nav = sdk_navigation;
            eprintln!(
                "[DRIVE] t={:.2} team={} pos=({:.0},{:.0}) hp={:.1} vis={:?} sdk_return={:?} nav_target_waypoint={:?} last_seen_pos={:?} seen_age={:.1} strategy_output={:?} final_input={:?} strategy_override={} safety_override={} hazards=fragfire:{}/{}",
                obs.time,
                obs.team_state.my_team,
                obs.pos.x,
                obs.pos.y,
                obs.hp,
                visible,
                sdk_movement.round().as_ivec2(),
                nav,
                self.last_enemy_pos.map(|p| (p.x, p.y)),
                obs.time - self.last_enemy_seen,
                before_safety_movement.round().as_ivec2(),
                input.movement.round().as_ivec2(),
                sdk_movement.dot(before_safety_movement) < 0.95,
                before_safety_movement
                    .normalize_or_zero()
                    .dot(input.movement.normalize_or_zero())
                    < 0.95,
                obs.grenade_threats
                    .iter()
                    .filter(|t| t.fuse > 0.0 && t.fuse <= 1.75)
                    .count(),
                obs.fire_hazards
                    .iter()
                    .filter(|h| h.remaining > 0.0)
                    .count(),
            );
        }
        input
    }
}
