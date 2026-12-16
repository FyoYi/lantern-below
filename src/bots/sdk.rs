//! Bot SDK for *Lantern Below* (灯下遗迹).
//!
//! All types needed to implement an autonomous tactical bot or RL agent live here.
//! Engine internals (ballistics, combat rules, fog-of-war enforcement) remain isolated in
//! `crate::editor::combat`. Custom bots receive the exact same fair observations (`BotView`)
//! as built-in bots: 120° FOV + 480×270 virtual camera rect + distance-attenuated sound cues.

#[allow(unused_imports)]
pub(crate) use super::BotModeScope;
#[allow(unused_imports)]
pub(crate) use crate::ammo::AmmoCaliber;
#[allow(unused_imports)]
pub(crate) use crate::armor::{ArmorLevel, ArmorState};
#[allow(unused_imports)]
pub(crate) use crate::editor::ai::{
    BotBrain, BotDropAction, BotInput, BotView, ControlZoneInfo, CrateInfo, DropInfo, FireHazard,
    GrenadeThreat, GrenadeThrow, IncomingShot, MatchStanding, ShopSnapshot, TEAM_MSG_COOLDOWN,
    TEAM_MSG_MAX_INBOX, TEAM_PACKET_BYTES, TeamMessage, TeamPacket, TeamSignal, TeamState,
    VisibleEnemy, VisibleTeammate, WeaponClass, skill_profile,
};
#[allow(unused_imports)]
pub(crate) use crate::editor::board::{
    Board, CELLS, CellKind, MAX_SLOTS, RADIUS, SIDE, TILE, cell, center, index, tier_label,
    tier_side,
};
#[allow(unused_imports)]
pub(crate) use crate::editor::combat::{
    HP, max_hp, INTERACT_RADIUS, Level, MatchConfig, MatchMode, MatchStats, PlayMode, Role, ShopItem,
    Slot, TeamPreset, default_crate_pool, skirmish_weapons, weapon_bit,
};
#[allow(unused_imports)]
pub(crate) use crate::editor::fog::{self, SmokeOccluder};
#[allow(unused_imports)]
pub(crate) use crate::grenade::{
    COMBAT_SLOTS, FRAG_FUSE, FRAG_RADIUS, GrenadeKind, MAX_THROW_RANGE, MAX_THROWABLE_STACK,
    MIN_THROW_RANGE, SLOT_PRIMARY_1, SLOT_PRIMARY_2, SLOT_SIDEARM, SLOT_THROWABLE, SMOKE_FUSE,
    SMOKE_RADIUS, SlotEntry, SlotItem, is_sidearm_weapon,
};
#[allow(unused_imports)]
pub(crate) use crate::gun_settings::{Field, FireMode, GunSettings, Tuning};
#[allow(unused_imports)]
pub(crate) use crate::sound_print::{SoundEvent, SoundKind};
#[allow(unused_imports)]
pub(crate) use crate::weapon::WeaponKind;
#[allow(unused_imports)]
pub(crate) use crate::weapon_settings::MeleeProfile;
#[allow(unused_imports)]
pub(crate) use crate::sim_math::{IVec2, Rect, Vec2, ivec2, vec2};

use std::sync::{OnceLock, RwLock};

pub(crate) const BOT_SDK_VERSION: u32 = 1;

const FOUR_DIRS: [IVec2; 4] = [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y];

/// Version-stable, data-driven weapon parameters for any weapon in the catalog
/// (including new firearms added later via `assets/firearms/` without changing bot interfaces).
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct WeaponSpec {
    pub kind: WeaponKind,
    pub class: WeaponClass,
    pub is_melee: bool,
    pub is_sidearm: bool,
    pub is_automatic: bool,
    pub damage_per_shot: f32,
    pub pellets: u8,
    pub fire_interval: f32,
    pub estimated_dps: f32,
    pub range: f32,
    pub projectile_speed: f32,
    pub spread_deg: f32,
    pub aim_spread_deg: f32,
    pub capacity: u8,
    pub reload_time: f32,
    pub move_scale: f32,
    pub sound_radius: f32,
}

fn active_settings() -> &'static RwLock<(Tuning, crate::weapon_settings::WeaponProfiles)> {
    static SETTINGS: OnceLock<RwLock<(Tuning, crate::weapon_settings::WeaponProfiles)>> =
        OnceLock::new();
    SETTINGS.get_or_init(|| {
        RwLock::new((
            Tuning::load(),
            crate::weapon_settings::WeaponProfiles::load(),
        ))
    })
}

pub fn sync_weapon_specs(
    tuning: &Tuning,
    profiles: &crate::weapon_settings::WeaponProfiles,
) {
    let mut guard = active_settings()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *guard = (*tuning, profiles.clone());
}

pub(crate) fn active_tuning_and_profiles() -> (Tuning, crate::weapon_settings::WeaponProfiles) {
    if let Some(pair) = crate::profile::current(|p| (p.tuning, p.weapons.clone())) {
        return pair;
    }
    let guard = active_settings()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    (guard.0, guard.1.clone())
}

/// Returns weapon class without requiring `WeaponKind` enum hardcoding in bots.
pub(crate) fn weapon_class(kind: WeaponKind) -> WeaponClass {
    WeaponClass::from_weapon(kind)
}

/// Returns data-driven ballistic/handling stats for any `WeaponKind` (safe for future catalog weapons).
pub(crate) fn weapon_spec(kind: WeaponKind) -> WeaponSpec {
    if let Some(spec) = crate::profile::current(|p| spec_from(kind, &p.tuning, &p.weapons)) {
        return spec;
    }
    let guard = active_settings()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    spec_from(kind, &guard.0, &guard.1)
}
fn spec_from(
    kind: WeaponKind,
    tuning: &Tuning,
    profiles: &crate::weapon_settings::WeaponProfiles,
) -> WeaponSpec {
    let sound_radius = profiles.attack_sound(kind);
    let sidearm = is_sidearm_weapon(kind);
    let class = WeaponClass::from_weapon(kind);

    if kind == WeaponKind::Shotgun || kind == WeaponKind::Crossbow || kind.magazine_fed() {
        let s = match kind {
            WeaponKind::Shotgun => tuning.shotgun,
            WeaponKind::Crossbow => tuning.crossbow,
            _ => kind
                .asset_index()
                .map_or(tuning.carbine, |idx| tuning.catalog[idx]),
        };
        let is_auto = s.mode_enabled(FireMode::Auto);
        let interval = if is_auto {
            s[Field::AutoInterval]
        } else {
            s[Field::SingleInterval]
        }
        .max(0.03);
        let pellets = s[Field::Pellets].max(1.0);
        let dmg = s[Field::Damage] * pellets;
        return WeaponSpec {
            kind,
            class,
            is_melee: false,
            is_sidearm: sidearm,
            is_automatic: is_auto,
            damage_per_shot: dmg,
            pellets: pellets.round() as u8,
            fire_interval: interval,
            estimated_dps: dmg / interval,
            range: s[Field::Range],
            projectile_speed: s[Field::Speed],
            spread_deg: s[Field::MuzzleSpread] + s[Field::IdleMax],
            aim_spread_deg: s[Field::MuzzleSpread] + s[Field::AimIdleMax],
            capacity: s.capacity(),
            reload_time: s[Field::ReloadTime],
            move_scale: s.move_scale(),
            sound_radius,
        };
    }

    let profile = profiles.melee(kind);
    let hit = profile.thrust();
    let recovery = if kind == WeaponKind::Saber {
        crate::balance::combat_balance().slash_cooldown
    } else {
        0.30
    };
    let interval = (recovery * profile.value(crate::weapon_settings::MeleeField::ThrustTime)
        / 100.0)
        .max(0.05);
    let dmg = f32::from(hit.damage);
    WeaponSpec {
        kind,
        class,
        is_melee: true,
        is_sidearm: sidearm,
        is_automatic: false,
        damage_per_shot: dmg,
        pellets: 1,
        fire_interval: interval,
        estimated_dps: dmg / interval,
        range: hit.reach,
        projectile_speed: 2000.0,
        spread_deg: 0.0,
        aim_spread_deg: 0.0,
        capacity: 0,
        reload_time: 0.0,
        move_scale: 1.0,
        sound_radius,
    }
}

/// Returns `WeaponSpec` descriptors for every playable Skirmish weapon (auto-updates if new guns are added).
pub(crate) fn available_weapon_specs() -> Vec<WeaponSpec> {
    crate::editor::combat::bot_weapons()
        .into_iter()
        .map(weapon_spec)
        .collect()
}

/// Live gold price for a Control Point shop item (mirrors `combat.json` / Dev Mode).
pub(crate) fn shop_price(item: ShopItem) -> u32 {
    crate::editor::combat::Battle::shop_price(item)
}

/// Initialization context handed to a bot factory when a match begins.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BotContext {
    pub id: usize,
    pub spawn: Vec2,
    pub level: Level,
    pub seed: u64,
}

/// Core interface implemented by every custom bot or RL policy wrapper.
///
/// Implementations must be `Send` so evaluation harnesses and parallel training
/// loops can drive bots across threads cleanly.
pub(crate) trait BotController: Send {
    /// SDK contract version targeted by this bot (`BOT_SDK_VERSION`).
    fn sdk_version(&self) -> u32 {
        BOT_SDK_VERSION
    }

    /// Human-readable identifier printed in duel/tournament leaderboards.
    fn name(&self) -> &'static str;

    /// Called once per simulation tick (60 Hz) while alive with this bot's fair observation.
    fn drive(&mut self, obs: &BotView<'_>) -> BotInput;

    /// Called when an acoustic event is emitted on the arena board.
    /// Fair bots should check `event.pos.distance(self_pos) < event.loudness * skill.hearing_mult`.
    fn on_sound(&mut self, _level: Level, _self_pos: Vec2, _event: SoundEvent, _time: f32) {}

    /// Called immediately when this bot takes hit or armor-absorb damage.
    /// `from_dir` points from the victim toward the incoming damage direction.
    fn on_hit(&mut self, _from_dir: Vec2, _time: f32) {}

    /// Global match kill-feed notification (useful for tracking weapons/survivors).
    fn on_kill_event(
        &mut self,
        _self_id: usize,
        _killer: usize,
        _victim: usize,
        _killer_weapon: WeaponKind,
    ) {
    }

    /// Called on respawn in Deathmatch modes so transient navigation/target caches can reset.
    fn on_respawn(&mut self, _spawn: Vec2) {}

    /// Picks next weapon upon respawn in `MatchMode::LoadoutDeathmatch`.
    fn choose_respawn_weapon(
        &self,
        _level: Level,
        _board: &Board,
        fallback: WeaponKind,
        _stats: &[MatchStats; MAX_SLOTS],
    ) -> WeaponKind {
        fallback
    }

    /// Selects preferred starting weapon when self-selection is enabled (`BOT_WEAPON=auto` or live difficulty slot).
    /// Must return one of `available`; invalid weapons fall back to `fallback`. Ignored in `LootDeathmatch`.
    fn choose_initial_weapon(
        &self,
        _board: &Board,
        _mode: MatchMode,
        _available: &[WeaponKind],
        fallback: WeaponKind,
    ) -> WeaponKind {
        fallback
    }

    /// Optionally equips 1 starting throwable in `SLOT_THROWABLE` (ignored in `LootDeathmatch`).
    fn choose_initial_throwable(&self, _board: &Board, _mode: MatchMode) -> Option<GrenadeKind> {
        None
    }

    /// Whether this bot accepts throwable pickups from crates and ground drops (built-in bots opt out).
    fn allows_throwables(&self) -> bool {
        true
    }

    /// Receives a radio packet sent by a teammate on the same faction.
    fn on_team_message(&mut self, _msg: TeamMessage) {}

    /// Picks respawn throwable on spawn/respawn in Team Deathmatch.
    fn choose_respawn_throwable(
        &self,
        _board: &Board,
        _mode: MatchMode,
        fallback: GrenadeKind,
    ) -> GrenadeKind {
        fallback
    }

    /// Chooses items to buy from the Control Point respawn shop given the current `ShopSnapshot`.
    /// Return `None` to defer to the engine's default auto-buyer.
    fn choose_shop_purchases(
        &mut self,
        _board: &Board,
        _shop: ShopSnapshot,
    ) -> Option<Vec<ShopItem>> {
        None
    }

    /// Picks next unlocked weapon on spawn/respawn in Team Deathmatch, given `unlocked` weapons
    /// (excluding weapons currently on reuse cooldown) and current `teammate_weapons`.
    fn choose_tdm_respawn_weapon(
        &self,
        level: Level,
        board: &Board,
        unlocked: &[WeaponKind],
        _teammate_weapons: &[WeaponKind],
        fallback: WeaponKind,
        stats: &[MatchStats; MAX_SLOTS],
    ) -> WeaponKind {
        let pick = self.choose_respawn_weapon(level, board, fallback, stats);
        if unlocked.contains(&pick) {
            pick
        } else {
            unlocked.first().copied().unwrap_or(fallback)
        }
    }

    /// Chooses an opening tactical spawn point index (`0..spawn_points.len()`) during pre-match prep.
    /// `ally_choices` lists spawn point indices already selected by teammates (enemy choices are hidden).
    fn choose_opening_spawn_point(
        &mut self,
        board: &Board,
        spawn_points: &[IVec2],
        ally_choices: &[usize],
        weapon: WeaponKind,
    ) -> usize {
        default_opening_spawn_choice(board, spawn_points, ally_choices, weapon)
    }
}

pub(crate) fn default_opening_spawn_choice(
    board: &Board,
    spawn_points: &[IVec2],
    ally_choices: &[usize],
    weapon: WeaponKind,
) -> usize {
    if spawn_points.is_empty() {
        return 0;
    }
    if let Some(&first_ally) = ally_choices.first() {
        return first_ally.min(spawn_points.len() - 1);
    }
    let side = board.side() as f32;
    let center = side * 0.5;
    let max_dist = (center * std::f32::consts::SQRT_2).max(1.0);
    let class = weapon_class(weapon);
    let mut best_idx = 0usize;
    let mut best_score = f32::NEG_INFINITY;
    for (idx, &tile) in spawn_points.iter().enumerate() {
        let mut cover = 0i32;
        for dy in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let n = tile + ivec2(dx, dy);
                if matches!(
                    board.cell_kind(n),
                    CellKind::StoneHigh | CellKind::StoneLow | CellKind::WoodHigh | CellKind::WoodLow
                ) {
                    cover += 1;
                }
            }
        }
        let dist_frac = (vec2(tile.x as f32 + 0.5 - center, tile.y as f32 + 0.5 - center).length()
            / max_dist)
            .clamp(0.0, 1.0);
        let range_pref = match class {
            WeaponClass::Sniper => dist_frac * 2.4,
            WeaponClass::Rifle => (1.0 - (dist_frac - 0.55).abs() * 2.0) * 1.4,
            WeaponClass::Shotgun | WeaponClass::Smg | WeaponClass::Spear | WeaponClass::Dagger => {
                (1.0 - dist_frac) * 2.0
            }
            WeaponClass::Pistol => (1.0 - dist_frac) * 1.2,
        };
        let score = (cover as f32).min(4.0) * 0.8 + range_pref;
        if score > best_score {
            best_score = score;
            best_idx = idx;
        }
    }
    best_idx
}

/// Built-in tactical AI wrapped as a `BotController` so `"easy"`, `"medium"`, and `"hard"`
/// participate in `BOT_REGISTRY` and round-robin tournaments alongside external AI bots.
pub(crate) struct BuiltinBot {
    name: &'static str,
    level: Level,
    brain: BotBrain,
}

impl BuiltinBot {
    pub fn new(name: &'static str, ctx: BotContext) -> Self {
        Self {
            name,
            level: ctx.level,
            brain: BotBrain::new(ctx.id, ctx.spawn),
        }
    }
}

impl BotController for BuiltinBot {
    fn name(&self) -> &'static str {
        self.name
    }

    fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
        self.brain.drive(obs)
    }

    fn on_sound(&mut self, _level: Level, self_pos: Vec2, event: SoundEvent, time: f32) {
        self.brain.on_sound(self.level, self_pos, event, time);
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
    }

    fn choose_respawn_weapon(
        &self,
        _level: Level,
        board: &Board,
        fallback: WeaponKind,
        stats: &[MatchStats; MAX_SLOTS],
    ) -> WeaponKind {
        self.brain
            .choose_respawn_weapon(self.level, board, fallback, stats)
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
                let rate = |w: WeaponKind| {
                    let s = weapon_spec(w);
                    if s.is_melee {
                        return -10.0;
                    }
                    let mut sc = s.estimated_dps * 0.6
                        + if s.is_automatic { 2.0 } else { 0.5 }
                        + (s.range / 360.0).clamp(0.3, 1.3) * 3.0;
                    if s.pellets > 1 {
                        sc += density * 4.5;
                    }
                    if !teammate_weapons.iter().any(|&tw| weapon_class(tw) == s.class) {
                        sc += 1.2;
                    }
                    sc
                };
                rate(a).total_cmp(&rate(b))
            })
            .unwrap_or(fallback)
    }

    fn allows_throwables(&self) -> bool {
        false
    }

    fn on_team_message(&mut self, msg: TeamMessage) {
        self.brain.on_team_message(msg);
    }

    fn choose_respawn_throwable(
        &self,
        board: &Board,
        _mode: MatchMode,
        _fallback: GrenadeKind,
    ) -> GrenadeKind {
        let density = board.density();
        if density <= 18 {
            GrenadeKind::Smoke
        } else if density >= 28 {
            GrenadeKind::Incendiary
        } else {
            GrenadeKind::Frag
        }
    }

    fn choose_shop_purchases(
        &mut self,
        _board: &Board,
        shop: ShopSnapshot,
    ) -> Option<Vec<ShopItem>> {
        let mut gold = shop.gold;
        let mut buys = Vec::new();
        let mut cur_weapon = shop.owned_weapon;

        if cur_weapon == WeaponKind::Pistol || cur_weapon == WeaponKind::Dagger {
            let mut candidates: Vec<(f32, u32, WeaponKind)> = available_weapon_specs()
                .into_iter()
                .filter(|spec| !spec.is_sidearm && !spec.is_melee)
                .filter_map(|spec| {
                    let price = shop_price(ShopItem::Weapon(spec.kind));
                    (price > 0 && price <= gold).then_some((spec.estimated_dps, price, spec.kind))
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
            for g in [GrenadeKind::Frag, GrenadeKind::Incendiary, GrenadeKind::Smoke] {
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
            && shop.pending_ammo_packs < 2
            && ammo_p <= gold
        {
            buys.push(ShopItem::Ammo);
        }

        Some(buys)
    }
}

/// Returns `true` if `from` has unobstructed line-of-sight to `to` (low cover blocks when `!jumping`).
pub(crate) fn has_los(board: &Board, from: Vec2, to: Vec2, jumping: bool) -> bool {
    fog::has_line_of_sight(board, from, to, jumping)
}

/// Casts a visibility ray from `eye` along `dir` (unit vector) and returns clearance distance in px.
pub(crate) fn ray_distance(board: &Board, eye: Vec2, dir: Vec2, jumping: bool) -> f32 {
    fog::ray_distance(board, eye, dir, jumping, |_| {})
}

/// Computes BFS tile step distance grid from `goal` across `Floor` cells (stride `SIDE = 80`, unreachable = `u16::MAX`).
pub(crate) fn bfs_distances(board: &Board, goal: IVec2) -> Vec<u16> {
    board.distances(goal)
}

/// Returns the best adjacent walkable neighbor tile stepping from `from` toward `goal`.
pub(crate) fn next_step_tile(board: &Board, from: IVec2, goal: IVec2) -> Option<IVec2> {
    if from == goal {
        return Some(goal);
    }
    let dist = board.distances(goal);
    let best = FOUR_DIRS
        .iter()
        .map(|&d| from + d)
        .filter(|&q| board.in_bounds(q) && !board.wall(q))
        .min_by_key(|&q| dist[index(q)])?;
    (dist[index(best)] != u16::MAX).then_some(best)
}
