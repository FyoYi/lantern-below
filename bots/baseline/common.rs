use crate::bots::sdk::*;

/// Official 80-point baseline SDK target version.
pub(crate) const SDK_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BaselineMode {
    Elim,
    Loot,
    Loadout,
}

pub(crate) fn score_weapon(
    spec: WeaponSpec,
    density: f32,
    target_dist: Option<f32>,
    mode: BaselineMode,
) -> f32 {
    if spec.is_melee {
        let bonus = match target_dist {
            Some(d) if d <= spec.range + 6.0 => 3.0,
            _ => -18.0,
        };
        return spec.damage_per_shot * 0.4 + bonus;
    }

    let mut score = spec.estimated_dps * 0.65
        + spec.damage_per_shot * 0.55
        + (spec.range / 360.0).clamp(0.35, 1.35) * 4.2
        + if spec.is_automatic { 2.4 } else { 0.7 }
        + (f32::from(spec.capacity) / 14.0).clamp(0.2, 2.0)
        + spec.move_scale * 2.4
        - spec.reload_time * 0.65
        - spec.aim_spread_deg * 0.25;

    if spec.pellets > 1 {
        score += density * 5.2 + 1.5;
    }
    if density < 0.24 && spec.range >= 400.0 && spec.aim_spread_deg <= 2.4 {
        score += 2.6;
    }
    match mode {
        BaselineMode::Elim => {
            score += (spec.range / 420.0).clamp(0.0, 1.4) * 1.6;
        }
        BaselineMode::Loot | BaselineMode::Loadout => {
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

pub(crate) struct BaselineBot {
    id: usize,
    mode: BaselineMode,
    level: Level,
    brain: BotBrain,
    swap_cooldown: f32,
    last_enemy_pos: Option<Vec2>,
    last_enemy_seen: f32,
    last_sound_pos: Option<(Vec2, f32)>,
    active_order: Option<(TeamSignal, Vec2, Option<usize>, f32)>,
    ally_loot_drop: Option<(Vec2, f32)>,
    focus_target: Option<(usize, f32)>,
    pending_order_reply: Option<(TeamSignal, Option<Vec2>, f32)>,
    last_order_sent: f32,
    last_share_time: f32,
    last_callout_time: f32,
    cached_goal: IVec2,
    cached_board_ver: u32,
    cached_dist: Vec<u16>,
}

impl BaselineBot {
    pub fn new(ctx: BotContext, mode: BaselineMode) -> Self {
        Self {
            id: ctx.id,
            mode,
            level: ctx.level,
            brain: BotBrain::new(ctx.id, ctx.spawn),
            swap_cooldown: 0.0,
            last_enemy_pos: None,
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

    fn best_weapon_in(&self, board: &Board, available: &[WeaponKind], fallback: WeaponKind) -> WeaponKind {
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
            obs.teammates.iter().any(|t| t.pos.distance_squared(p) <= r2)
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
                    || (self.mode == BaselineMode::Loot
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
                // Keep strict blast safety distance (>= 62px) and protect teammates from friendly splash zones.
                if !(62.0..=MAX_THROW_RANGE).contains(&dist) || ally_unsafe(lead_pos, FRAG_RADIUS + 20.0) {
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
                if !(64.0..=MAX_THROW_RANGE).contains(&dist) || ally_unsafe(candidate.0, 70.0) {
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
                && (cur_spec.is_melee || cur_spec.is_sidearm || has_free_primary || obs.throwable.is_none())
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
        let mag_dry_in_combat = enemy_dist.is_some()
            && (obs.ammo.is_some_and(|(r, _)| r == 0) || obs.reloading);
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

    fn try_share_spare_gear(&mut self, obs: &BotView<'_>, density: f32) -> Option<(Vec2, Option<BotDropAction>, Option<TeamPacket>)> {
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
            .min_by(|a, b| a.pos.distance_squared(obs.pos).total_cmp(&b.pos.distance_squared(obs.pos)))?;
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
            self.focus_target = msg.packet.target_id.map(|id| (id, msg.time));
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
        if obs.team_state.team_size < 2 || obs.teammates.is_empty() || obs.time - self.last_order_sent < 1.4 {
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
        if let Some(enemy) = obs.visible_enemies.iter().min_by(|a, b| {
            a.hp.total_cmp(&b.hp)
                .then_with(|| a.armor.tier().cmp(&b.armor.tier()))
        }) {
            if let Some(flanker) = obs
                .teammates
                .iter()
                .max_by(|a, b| {
                    let score = |t: &&VisibleTeammate| {
                        let s = weapon_spec(t.weapon);
                        (if s.is_automatic || s.pellets > 1 { 200.0 } else { 0.0 })
                            - t.pos.distance(enemy.pos) * 0.35
                    };
                    score(a).total_cmp(&score(b))
                })
            {
                let dir_from_enemy = (obs.pos - enemy.pos).normalize_or_zero();
                let side = if (obs.id + flanker.id).is_multiple_of(2) {
                    vec2(-dir_from_enemy.y, dir_from_enemy.x)
                } else {
                    vec2(dir_from_enemy.y, -dir_from_enemy.x)
                };
                let flank_pt = Self::nearest_walkable_world(obs.board, enemy.pos + side * 95.0);
                self.last_order_sent = obs.time;
                return Some(TeamPacket::order(
                    TeamSignal::AssignFlank,
                    Some(flanker.id),
                    Some(flank_pt),
                    Some(enemy.id),
                ));
            }
            self.last_order_sent = obs.time;
            return Some(TeamPacket::order(
                TeamSignal::FocusTarget,
                None,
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

impl BotController for BaselineBot {
    fn sdk_version(&self) -> u32 {
        SDK_VERSION
    }

    fn name(&self) -> &'static str {
        match self.mode {
            BaselineMode::Elim => "baseline/elim",
            BaselineMode::Loot => "baseline/loot",
            BaselineMode::Loadout => "baseline/loadout",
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
        unlocked
            .iter()
            .copied()
            .max_by(|&a, &b| {
                let score_with_diversity = |w: WeaponKind| {
                    let s = weapon_spec(w);
                    let base = score_weapon(s, density, None, self.mode);
                    let dup_count = teammate_weapons
                        .iter()
                        .filter(|&&tw| weapon_class(tw) == s.class)
                        .count();
                    let div_bonus = if dup_count == 0 {
                        1.6
                    } else {
                        -(dup_count as f32) * 0.75
                    };
                    base + div_bonus
                };
                score_with_diversity(a).total_cmp(&score_with_diversity(b))
            })
            .unwrap_or(fallback)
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
                    (price > 0 && price <= gold)
                        .then(|| (score_weapon(spec, density, None, self.mode), price, spec.kind))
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
                [GrenadeKind::Incendiary, GrenadeKind::Frag, GrenadeKind::Smoke]
            } else {
                [GrenadeKind::Frag, GrenadeKind::Smoke, GrenadeKind::Incendiary]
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
            SoundKind::Gunshot
                | SoundKind::HeavyShot
                | SoundKind::Explosion
                | SoundKind::Crate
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
            self.last_enemy_pos = Some(nearest.pos);
            self.last_enemy_seen = obs.time;
        }

        let mut input = self.brain.drive(obs);
        let density = obs.board.density() as f32 / 100.0;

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
        if let Some((ft_id, ft_t)) = self.focus_target {
            if obs.time - ft_t > 3.5 {
                self.focus_target = None;
            } else if let Some(fe) = obs.visible_enemies.iter().find(|e| e.id == ft_id && !e.invuln)
                && obs.pos.distance(fe.pos) <= obs.range
                && has_los(obs.board, obs.pos, fe.pos, obs.lift > 0.0)
            {
                let to_fe = (fe.pos + fe.velocity * 0.08 - obs.pos).normalize_or_zero();
                if to_fe != Vec2::ZERO {
                    input.aim = to_fe;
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
            input.movement =
                self.step_toward_world(obs.board, obs.board_version, obs.pos, snd_pos);
            input.run = true;
        }

        if let Some(slot_idx) = self.pick_switch_slot(obs, density) {
            input.switch_slot = Some(slot_idx);
            self.swap_cooldown = 1.0;
        }

        if let Some(throw_req) = self.try_tactical_throw(obs) {
            input.throw_grenade = Some(throw_req);
        }

        // Squad Leader direct tactical commands & callout ack.
        if input.team_message.is_none() {
            if let Some(order_pkt) = self.issue_leader_orders(obs, density) {
                input.team_message = Some(order_pkt);
            } else if obs.time - self.last_callout_time >= 0.55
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
                BaselineMode::Elim => {
                    if obs.hp < 7.2
                        && obs.standing.alive_fighters > 2
                        && obs.visible_enemies.is_empty()
                    {
                        input.run = false;
                    }
                }
                BaselineMode::Loot | BaselineMode::Loadout => {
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

        input
    }
}
