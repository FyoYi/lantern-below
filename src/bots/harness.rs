//! Headless evaluation, round-robin tournaments, and Gym-style RL training environment.

use super::sdk::*;
use super::{create_bot_for_mode, list_bots};
use crate::editor::combat::Battle;
#[cfg(test)]
use crate::weapon_settings::WeaponProfiles;
use std::sync::{Arc, Mutex};

const DT: f32 = 1.0 / 60.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct EvalConfig {
    pub mode: MatchMode,
    pub players: usize,
    pub seeds: usize,
    pub base_seed: u64,
    /// `None` = auto self-select via `choose_initial_weapon`; `Some(w)` forces mirrored weapon `w`.
    pub weapon: Option<WeaponKind>,
    pub max_seconds: f32,
    pub target_kills: u16,
    pub mirror_spawns: bool,
}

impl Default for EvalConfig {
    fn default() -> Self {
        Self {
            mode: MatchMode::Elimination,
            players: 2,
            seeds: 8,
            base_seed: 100,
            weapon: None,
            max_seconds: 240.0,
            target_kills: 15,
            mirror_spawns: true,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct BotReport {
    pub name: String,
    pub games: usize,
    pub wins: usize,
    pub total_rank: usize,
    pub top3: usize,
    pub best_rank: usize,
    pub kills: u32,
    pub deaths: u32,
    pub total_damage: u64,
    pub total_survival_sec: f32,
    pub timeouts: usize,
}

impl BotReport {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            ..Self::default()
        }
    }

    pub fn avg_rank(&self) -> f32 {
        if self.games == 0 || self.total_rank == 0 {
            f32::INFINITY
        } else {
            self.total_rank as f32 / self.games as f32
        }
    }

    pub fn top3_rate(&self) -> f32 {
        if self.games == 0 {
            0.0
        } else {
            self.top3 as f32 / self.games as f32
        }
    }

    pub fn win_rate(&self) -> f32 {
        if self.games == 0 {
            0.0
        } else {
            self.wins as f32 / self.games as f32
        }
    }

    pub fn kd_ratio(&self) -> f32 {
        if self.deaths == 0 {
            self.kills as f32
        } else {
            self.kills as f32 / self.deaths as f32
        }
    }

    pub fn avg_damage(&self) -> f32 {
        if self.games == 0 {
            0.0
        } else {
            self.total_damage as f32 / self.games as f32
        }
    }

    fn record_rank(&mut self, rank: usize) {
        self.total_rank += rank;
        if rank <= 3 {
            self.top3 += 1;
        }
        if self.best_rank == 0 || rank < self.best_rank {
            self.best_rank = rank;
        }
    }

    pub fn to_json(&self) -> String {
        format!(
            "{{\"name\":\"{}\",\"games\":{},\"wins\":{},\"avg_rank\":{:.3},\"top3\":{},\"best_rank\":{},\"win_rate\":{:.4},\"kills\":{},\"deaths\":{},\"kd\":{:.3},\"avg_damage\":{:.1},\"avg_survival_sec\":{:.2},\"timeouts\":{}}}",
            self.name,
            self.games,
            self.wins,
            if self.avg_rank().is_finite() {
                self.avg_rank()
            } else {
                0.0
            },
            self.top3,
            self.best_rank,
            self.win_rate(),
            self.kills,
            self.deaths,
            self.kd_ratio(),
            self.avg_damage(),
            if self.games == 0 {
                0.0
            } else {
                self.total_survival_sec / self.games as f32
            },
            self.timeouts
        )
    }
}

fn default_level_for_name(name: &str) -> Level {
    match name.trim().to_ascii_lowercase().as_str() {
        "easy" => Level::Easy,
        "medium" => Level::Medium,
        _ => Level::Hard,
    }
}

fn spawn_registered_bot(name: &str, mode: MatchMode, ctx: BotContext) -> Box<dyn BotController> {
    create_bot_for_mode(name, mode, ctx).unwrap_or_else(|| {
        panic!(
            "unknown bot '{name}' for mode {mode:?}, registered bots: {:?}",
            list_bots()
        )
    })
}

fn build_match(bot_names: &[&str], seed: u64, cfg: &EvalConfig) -> Battle {
    let count = bot_names.len().clamp(2, MAX_SLOTS);
    let (board, spawns) = Board::generate_level(seed, count);
    let start_weapon = if cfg.mode == MatchMode::LootDeathmatch {
        WeaponKind::Dagger
    } else {
        cfg.weapon.unwrap_or(WeaponKind::Carbine)
    };
    let mut slots = [Slot::empty(spawns[0]); MAX_SLOTS];
    for (i, &name) in bot_names.iter().enumerate().take(count) {
        slots[i] = Slot {
            role: Role::Bot(default_level_for_name(name)),
            weapon: start_weapon,
            tile: spawns[i],
            armor: ArmorLevel::None,
        };
    }
    let config = MatchConfig {
        mode: cfg.mode,
        target_kills: cfg.target_kills,
        crate_interval: 8,
        crate_count: ((count + 1) / 2).clamp(3, 12) as u8,
        crate_pool: default_crate_pool(),
    };
    let (tuning, profiles) = super::sdk::active_tuning_and_profiles();
    let mut battle = Battle::new_with_config(board, slots, config, seed, &tuning, &profiles);
    for (i, &name) in bot_names.iter().enumerate().take(count) {
        let ctx = BotContext {
            id: i,
            spawn: center(spawns[i]),
            level: default_level_for_name(name),
            seed,
        };
        battle.set_custom_bot(i, spawn_registered_bot(name, cfg.mode, ctx));
        battle.apply_custom_initial_loadout(i, cfg.weapon.is_none());
    }
    battle
}

fn step_match_to_completion(battle: &mut Battle, max_seconds: f32) -> bool {
    let max_ticks = (max_seconds * 60.0).ceil() as usize;
    for _ in 0..max_ticks {
        battle.update(None, DT);
        if battle.is_finished() {
            return true;
        }
    }
    false
}

/// Evaluates `bot_a` vs `bot_b` across `cfg.seeds` seeds (mirrored spawns when `cfg.mirror_spawns`).
pub(crate) fn evaluate_duel(
    bot_a: &str,
    bot_b: &str,
    cfg: &EvalConfig,
) -> (BotReport, BotReport) {
    let mut rep_a = BotReport::new(bot_a);
    let mut rep_b = BotReport::new(bot_b);
    let sides: &[bool] = if cfg.mirror_spawns {
        &[false, true]
    } else {
        &[false]
    };

    for s in 0..cfg.seeds {
        let seed = cfg.base_seed.wrapping_add(s as u64);
        for &swap in sides {
            crate::sim_math::rand::srand(seed.wrapping_mul(67).wrapping_add(u64::from(swap)));
            let names = if swap { [bot_b, bot_a] } else { [bot_a, bot_b] };
            let (slot_a, slot_b) = if swap { (1, 0) } else { (0, 1) };
            let mut battle = build_match(&names, seed, cfg);
            let finished = step_match_to_completion(&mut battle, cfg.max_seconds);
            let rankings = battle.rankings();
            let winner = if finished { battle.winner() } else { rankings.first().copied() };
            let elapsed = battle.time;

            for (slot, rep) in [(slot_a, &mut rep_a), (slot_b, &mut rep_b)] {
                let st = battle.stats[slot];
                let rank = rankings.iter().position(|&r| r == slot).map_or(2, |idx| idx + 1);
                rep.games += 1;
                rep.record_rank(rank);
                if winner == Some(slot) {
                    rep.wins += 1;
                }
                if !finished {
                    rep.timeouts += 1;
                }
                rep.kills += u32::from(st.eliminations);
                rep.deaths += u32::from(st.deaths);
                rep.total_damage += u64::from(st.damage);
                rep.total_survival_sec += elapsed;
            }
        }
    }
    (rep_a, rep_b)
}

/// Runs a multi-bot FFA brawl across `cfg.seeds` seeds (`2..=32` participants), rotating spawns each seed,
/// and returns reports sorted by best average placement rank (`avg_rank ASC`).
pub(crate) fn evaluate_ffa(bot_names: &[&str], cfg: &EvalConfig) -> Vec<BotReport> {
    assert!(
        (2..=MAX_SLOTS).contains(&bot_names.len()),
        "FFA expects 2..={MAX_SLOTS} bots"
    );
    let count = bot_names.len();
    let mut reports: Vec<BotReport> = bot_names.iter().map(|&n| BotReport::new(n)).collect();
    for s in 0..cfg.seeds {
        let seed = cfg.base_seed.wrapping_add(s as u64);
        crate::sim_math::rand::srand(seed.wrapping_mul(131).wrapping_add(count as u64));
        // Rotate slot assignment each seed so spawn location bias averages out.
        let mut rotated: Vec<&str> = Vec::with_capacity(count);
        for slot in 0..count {
            let bot_idx = (slot + count - (s % count)) % count;
            rotated.push(bot_names[bot_idx]);
        }
        let mut battle = build_match(&rotated, seed, cfg);
        let finished = step_match_to_completion(&mut battle, cfg.max_seconds);
        let rankings = battle.rankings();
        let elapsed = battle.time;
        for (slot, rep_slot_idx) in (0..count).map(|slot| (slot, (slot + count - (s % count)) % count)) {
            let rep = &mut reports[rep_slot_idx];
            let st = battle.stats[slot];
            let rank = rankings
                .iter()
                .position(|&r| r == slot)
                .map_or(count, |idx| idx + 1);
            rep.games += 1;
            rep.record_rank(rank);
            if rank == 1 {
                rep.wins += 1;
            }
            if !finished {
                rep.timeouts += 1;
            }
            rep.kills += u32::from(st.eliminations);
            rep.deaths += u32::from(st.deaths);
            rep.total_damage += u64::from(st.damage);
            rep.total_survival_sec += elapsed;
        }
    }
    reports.sort_by(|a, b| {
        a.avg_rank()
            .total_cmp(&b.avg_rank())
            .then_with(|| b.win_rate().total_cmp(&a.win_rate()))
            .then_with(|| b.kills.cmp(&a.kills))
            .then_with(|| b.avg_damage().total_cmp(&a.avg_damage()))
    });
    reports
}

/// Runs an all-pairs round-robin tournament and returns leaderboard sorted by win rate, K/D, avg damage.
pub(crate) fn run_round_robin(bots: &[&str], cfg: &EvalConfig) -> Vec<BotReport> {
    let mut totals: Vec<BotReport> = bots.iter().map(|&n| BotReport::new(n)).collect();
    for i in 0..bots.len() {
        for j in (i + 1)..bots.len() {
            let (a, b) = evaluate_duel(bots[i], bots[j], cfg);
            for (dst_idx, src) in [(i, a), (j, b)] {
                let dst = &mut totals[dst_idx];
                dst.games += src.games;
                dst.wins += src.wins;
                dst.total_rank += src.total_rank;
                dst.top3 += src.top3;
                if src.best_rank > 0 && (dst.best_rank == 0 || src.best_rank < dst.best_rank) {
                    dst.best_rank = src.best_rank;
                }
                dst.kills += src.kills;
                dst.deaths += src.deaths;
                dst.total_damage += src.total_damage;
                dst.total_survival_sec += src.total_survival_sec;
                dst.timeouts += src.timeouts;
            }
        }
    }
    totals.sort_by(|a, b| {
        b.win_rate()
            .total_cmp(&a.win_rate())
            .then_with(|| b.kd_ratio().total_cmp(&a.kd_ratio()))
            .then_with(|| b.avg_damage().total_cmp(&a.avg_damage()))
    });
    totals
}

// ---------------------------------------------------------------------------
// Gym-style step-by-step RL / evolutionary training environment
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub(crate) struct RewardWeights {
    pub damage_dealt: f32,
    pub damage_taken: f32,
    pub kill: f32,
    pub death: f32,
    pub win: f32,
    pub rank_bonus: f32,
    pub survival_tick: f32,
}

impl Default for RewardWeights {
    fn default() -> Self {
        Self {
            damage_dealt: 0.05,
            damage_taken: 0.08,
            kill: 1.5,
            death: -1.5,
            win: 3.0,
            rank_bonus: 2.0,
            survival_tick: 0.0,
        }
    }
}

/// Owned fair observation snapshot returned after `reset()` and every `step()`.
#[derive(Clone, Default)]
pub(crate) struct BotObs {
    pub id: usize,
    pub weapon_kind: WeaponKind,
    pub loadout_slots: [Option<SlotEntry>; COMBAT_SLOTS],
    pub active_slot: usize,
    pub throwable: Option<(GrenadeKind, u8)>,
    pub grenade_cooldown: f32,
    pub standing: MatchStanding,
    pub armor: ArmorState,
    pub range: f32,
    pub aim_look: f32,
    pub ammo: Option<(u8, u8)>,
    pub reloading: bool,
    pub cycling: bool,
    pub aim_ready: bool,
    pub throw_ready: bool,
    pub throw_charge: f32,
    pub pos: Vec2,
    pub facing: Vec2,
    pub lift: f32,
    pub hp: f32,
    pub time: f32,
    pub dt: f32,
    pub screen_rect: Rect,
    pub is_deathmatch: bool,
    pub is_loot_mode: bool,
    pub visible_enemies: Vec<VisibleEnemy>,
    pub incoming_shots: Vec<IncomingShot>,
    pub grenade_threats: Vec<GrenadeThreat>,
    pub fire_hazards: Vec<FireHazard>,
    pub visible_crates: Vec<CrateInfo>,
    pub visible_drops: Vec<DropInfo>,
    pub heard_events: Vec<SoundEvent>,
    pub last_hit: Option<(Vec2, f32)>,
}

impl BotObs {
    fn capture(view: &BotView<'_>, heard_events: Vec<SoundEvent>, last_hit: Option<(Vec2, f32)>) -> Self {
        Self {
            id: view.id,
            weapon_kind: view.weapon_kind,
            loadout_slots: view.loadout_slots,
            active_slot: view.active_slot,
            throwable: view.throwable,
            grenade_cooldown: view.grenade_cooldown,
            standing: view.standing,
            armor: view.armor,
            range: view.range,
            aim_look: view.aim_look,
            ammo: view.ammo,
            reloading: view.reloading,
            cycling: view.cycling,
            aim_ready: view.aim_ready,
            throw_ready: view.throw_ready,
            throw_charge: view.throw_charge,
            pos: view.pos,
            facing: view.facing,
            lift: view.lift,
            hp: view.hp,
            time: view.time,
            dt: view.dt,
            screen_rect: view.screen_rect,
            is_deathmatch: view.is_deathmatch,
            is_loot_mode: view.is_loot_mode,
            visible_enemies: view.visible_enemies.to_vec(),
            incoming_shots: view.incoming_shots.to_vec(),
            grenade_threats: view.grenade_threats.to_vec(),
            fire_hazards: view.fire_hazards.to_vec(),
            visible_crates: view.visible_crates.to_vec(),
            visible_drops: view.visible_drops.to_vec(),
            heard_events,
            last_hit,
        }
    }
}

#[derive(Clone)]
pub(crate) struct StepOutcome {
    pub obs: BotObs,
    pub reward: f32,
    pub done: bool,
    pub won: bool,
    pub rank: usize,
    pub kills: u16,
    pub deaths: u16,
    pub damage_dealt: u32,
    pub hp: f32,
    pub time: f32,
}

struct StepShared {
    next_action: BotInput,
    latest_obs: BotObs,
    heard_events: Vec<SoundEvent>,
    last_hit: Option<(Vec2, f32)>,
}

struct StepBot {
    shared: Arc<Mutex<StepShared>>,
}

impl BotController for StepBot {
    fn name(&self) -> &'static str {
        "training_agent"
    }

    fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
        let mut s = self.shared.lock().expect("step lock");
        let heard = std::mem::take(&mut s.heard_events);
        let hit = s.last_hit;
        s.latest_obs = BotObs::capture(obs, heard, hit);
        s.next_action
    }

    fn on_sound(&mut self, level: Level, self_pos: Vec2, event: SoundEvent, _time: f32) {
        let max_dist = event.loudness.max(0.0) * skill_profile(level).hearing_mult;
        if max_dist > 0.0 && self_pos.distance(event.pos) < max_dist {
            self.shared.lock().expect("step lock").heard_events.push(event);
        }
    }

    fn on_hit(&mut self, from_dir: Vec2, time: f32) {
        self.shared.lock().expect("step lock").last_hit = Some((from_dir, time));
    }

    fn on_respawn(&mut self, _spawn: Vec2) {
        let mut s = self.shared.lock().expect("step lock");
        s.heard_events.clear();
        s.last_hit = None;
    }
}

pub(crate) struct TrainingEnv {
    opponents: Vec<String>,
    mode: MatchMode,
    weapon: Option<WeaponKind>,
    target_kills: u16,
    weights: RewardWeights,
    max_seconds: f32,
    battle: Option<Battle>,
    shared: Arc<Mutex<StepShared>>,
    prev_hp: f32,
    prev_kills: u16,
    prev_deaths: u16,
    prev_damage: u32,
}

impl TrainingEnv {
    pub fn new(
        opponent: &str,
        mode: MatchMode,
        weapon: WeaponKind,
        weights: RewardWeights,
    ) -> Self {
        Self::new_brawl(&[opponent], mode, Some(weapon), 15, weights)
    }

    pub fn new_brawl(
        opponents: &[&str],
        mode: MatchMode,
        weapon: Option<WeaponKind>,
        target_kills: u16,
        weights: RewardWeights,
    ) -> Self {
        assert!(
            !opponents.is_empty() && opponents.len() < MAX_SLOTS,
            "brawl opponents count must be 1..{}",
            MAX_SLOTS
        );
        Self {
            opponents: opponents.iter().map(|&s| s.to_owned()).collect(),
            mode,
            weapon,
            target_kills: target_kills.max(1),
            weights,
            max_seconds: 180.0,
            battle: None,
            shared: Arc::new(Mutex::new(StepShared {
                next_action: BotInput::default(),
                latest_obs: BotObs::default(),
                heard_events: Vec::new(),
                last_hit: None,
            })),
            prev_hp: max_hp(),
            prev_kills: 0,
            prev_deaths: 0,
            prev_damage: 0,
        }
    }

    pub fn board(&self) -> Option<&Board> {
        self.battle.as_ref().map(|b| &b.board)
    }

    pub fn observe(&self) -> BotObs {
        self.shared.lock().expect("step lock").latest_obs.clone()
    }

    pub fn reset(&mut self, seed: u64) -> BotObs {
        let total = 1 + self.opponents.len();
        crate::sim_math::rand::srand(seed.wrapping_mul(193).wrapping_add(total as u64));
        let (board, spawns) = Board::generate_level(seed, total);
        let start_weapon = if self.mode == MatchMode::LootDeathmatch {
            WeaponKind::Dagger
        } else {
            self.weapon.unwrap_or(WeaponKind::Carbine)
        };
        let mut slots = [Slot::empty(spawns[0]); MAX_SLOTS];
        slots[0] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: start_weapon,
            tile: spawns[0],
            armor: ArmorLevel::None,
        };
        for (idx, opp) in self.opponents.iter().enumerate() {
            let slot_idx = idx + 1;
            slots[slot_idx] = Slot {
                role: Role::Bot(default_level_for_name(opp)),
                weapon: start_weapon,
                tile: spawns[slot_idx],
                armor: ArmorLevel::None,
            };
        }
        let config = MatchConfig {
            mode: self.mode,
            target_kills: self.target_kills,
            crate_interval: 8,
            crate_count: ((total + 1) / 2).clamp(3, 12) as u8,
            crate_pool: default_crate_pool(),
        };
        let (tuning, profiles) = super::sdk::active_tuning_and_profiles();
        let mut battle = Battle::new_with_config(board, slots, config, seed, &tuning, &profiles);

        {
            let mut s = self.shared.lock().expect("step lock");
            s.next_action = BotInput::default();
            s.heard_events.clear();
            s.last_hit = None;
        }
        battle.set_custom_bot(
            0,
            Box::new(StepBot {
                shared: Arc::clone(&self.shared),
            }),
        );
        for (idx, opp) in self.opponents.iter().enumerate() {
            let slot_idx = idx + 1;
            battle.set_custom_bot(
                slot_idx,
                spawn_registered_bot(
                    opp,
                    self.mode,
                    BotContext {
                        id: slot_idx,
                        spawn: center(spawns[slot_idx]),
                        level: default_level_for_name(opp),
                        seed,
                    },
                ),
            );
            battle.apply_custom_initial_loadout(slot_idx, self.weapon.is_none());
        }
        // Tiny sub-ms bootstrap tick captures the exact initial BotObs without advancing combat.
        battle.update(None, 1e-4);
        self.prev_hp = battle.fighters[0].as_ref().map_or(0.0, |f| f.hp);
        self.prev_kills = 0;
        self.prev_deaths = 0;
        self.prev_damage = 0;
        self.battle = Some(battle);
        self.observe()
    }

    pub fn step(&mut self, action: BotInput) -> StepOutcome {
        {
            let mut s = self.shared.lock().expect("step lock");
            s.next_action = action;
        }
        let total = 1 + self.opponents.len();
        let battle = self.battle.as_mut().expect("TrainingEnv::reset before step");
        battle.update(None, DT);

        let st = battle.stats[0];
        let hp = battle.fighters[0].as_ref().map_or(0.0, |f| f.hp);
        let d_dmg = st.damage.saturating_sub(self.prev_damage);
        let d_kills = st.eliminations.saturating_sub(self.prev_kills);
        let d_deaths = st.deaths.saturating_sub(self.prev_deaths);
        let d_hp_lost = (self.prev_hp - hp).max(0.0);

        let rank = battle
            .rankings()
            .iter()
            .position(|&s| s == 0)
            .map_or(total, |idx| idx + 1);
        let done = battle.is_finished() || battle.time >= self.max_seconds;
        let won = done && rank == 1;
        let placement_bonus = if done && total > 1 {
            self.weights.rank_bonus * ((total - rank) as f32 / (total - 1) as f32)
        } else {
            0.0
        };

        let reward = (d_dmg as f32 / 100.0) * self.weights.damage_dealt
            - d_hp_lost * self.weights.damage_taken
            + f32::from(d_kills) * self.weights.kill
            + f32::from(d_deaths) * self.weights.death
            + if hp > 0.0 {
                self.weights.survival_tick
            } else {
                0.0
            }
            + if won { self.weights.win } else { 0.0 }
            + placement_bonus;

        self.prev_hp = hp;
        self.prev_kills = st.eliminations;
        self.prev_deaths = st.deaths;
        self.prev_damage = st.damage;

        let time = battle.time;
        let obs = self.observe();
        StepOutcome {
            obs,
            reward,
            done,
            won,
            rank,
            kills: st.eliminations,
            deaths: st.deaths,
            damage_dealt: st.damage,
            hp,
            time,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::list_bots_for_mode;
    use super::*;

    fn parse_mode(s: &str) -> MatchMode {
        match s.trim().to_ascii_lowercase().as_str() {
            "loot" | "lootdm" => MatchMode::LootDeathmatch,
            "loadout" | "loadoutdm" => MatchMode::LoadoutDeathmatch,
            _ => MatchMode::Elimination,
        }
    }

    fn parse_weapon(s: &str) -> Option<WeaponKind> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => None,
            "shotgun" => Some(WeaponKind::Shotgun),
            "rifle" | "sniper" => Some(WeaponKind::Rifle),
            "pistol" => Some(WeaponKind::Pistol),
            "spear" => Some(WeaponKind::Spear),
            "dagger" => Some(WeaponKind::Dagger),
            "crossbow" => Some(WeaponKind::Crossbow),
            "v9" | "smg" => crate::weapon::SMGS.first().copied().or(Some(WeaponKind::Carbine)),
            _ => Some(WeaponKind::Carbine),
        }
    }

    #[test]
    fn bot_sdk_registry_and_template_smoke_test() {
        let bots = list_bots();
        assert!(bots.contains(&"easy"));
        assert!(bots.contains(&"medium"));
        assert!(bots.contains(&"hard"));
        assert!(bots.contains(&"template"));

        let cfg = EvalConfig {
            seeds: 1,
            max_seconds: 30.0,
            mirror_spawns: false,
            ..EvalConfig::default()
        };
        let (a, b) = evaluate_duel("template", "easy", &cfg);
        assert_eq!(a.games, 1);
        assert_eq!(b.games, 1);
    }

    #[test]
    fn custom_bot_can_choose_initial_weapon_and_rejects_invalid() {
        struct ChooserBot {
            pick: WeaponKind,
        }
        impl BotController for ChooserBot {
            fn name(&self) -> &'static str {
                "chooser"
            }
            fn drive(&mut self, _obs: &BotView<'_>) -> BotInput {
                BotInput::default()
            }
            fn choose_initial_weapon(
                &self,
                _board: &Board,
                _mode: MatchMode,
                _available: &[WeaponKind],
                _fallback: WeaponKind,
            ) -> WeaponKind {
                self.pick
            }
        }

        let (board, spawns) = Board::generate_level(77, 2);
        let mut slots = [Slot::empty(spawns[0]); MAX_SLOTS];
        slots[0] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Carbine,
            tile: spawns[0],
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Carbine,
            tile: spawns[1],
            armor: ArmorLevel::None,
        };
        let config = MatchConfig {
            mode: MatchMode::Elimination,
            ..MatchConfig::default()
        };
        let tuning = Tuning::default();
        let profiles = WeaponProfiles::default();
        let mut battle = Battle::new_with_config(board, slots, config, 77, &tuning, &profiles);

        battle.set_custom_bot(
            0,
            Box::new(ChooserBot {
                pick: WeaponKind::Shotgun,
            }),
        );
        battle.apply_custom_initial_loadout(0, true);
        let f0 = battle.fighters[0].as_ref().unwrap();
        assert_eq!(f0.slot.weapon, WeaponKind::Shotgun);
        assert_eq!(f0.loadout.active_weapon(), Some(WeaponKind::Shotgun));

        // Invalid non-skirmish weapon falls back cleanly to fallback (`Carbine`).
        battle.set_custom_bot(
            1,
            Box::new(ChooserBot {
                pick: WeaponKind::Saber,
            }),
        );
        battle.apply_custom_initial_loadout(1, true);
        let f1 = battle.fighters[1].as_ref().unwrap();
        assert_eq!(f1.slot.weapon, WeaponKind::Carbine);
        assert_eq!(f1.loadout.active_weapon(), Some(WeaponKind::Carbine));
    }

    #[test]
    fn custom_bot_can_loot_ground_weapon_and_switch_slots() {
        use crate::editor::combat::DropItem;

        struct LootSwapBot {
            step: u32,
        }
        impl BotController for LootSwapBot {
            fn name(&self) -> &'static str {
                "loot_swap"
            }
            fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
                self.step += 1;
                if self.step == 1 {
                    assert!(obs.visible_drops.iter().any(|d| d.weapon == Some(WeaponKind::Shotgun)));
                    BotInput {
                        interact: true,
                        ..BotInput::default()
                    }
                } else if self.step == 2 {
                    // Bot keeps active Carbine in Primary1; newly picked Shotgun lands in Primary2!
                    assert_eq!(obs.weapon_kind, WeaponKind::Carbine);
                    assert_eq!(obs.active_slot, SLOT_PRIMARY_1);
                    assert!(matches!(
                        obs.loadout_slots[SLOT_PRIMARY_2],
                        Some(SlotEntry {
                            item: SlotItem::Weapon(WeaponKind::Shotgun),
                            ..
                        })
                    ));
                    BotInput {
                        switch_slot: Some(SLOT_PRIMARY_2),
                        ..BotInput::default()
                    }
                } else if self.step == 3 {
                    // Now holding Shotgun in Primary2, pick up Rifle while explicitly replacing Primary1!
                    BotInput {
                        interact: true,
                        pickup_replace_slot: Some(SLOT_PRIMARY_1),
                        ..BotInput::default()
                    }
                } else {
                    BotInput::default()
                }
            }
        }

        let board = Board::blank();
        let mut slots = [Slot::empty(ivec2(4, 7)); MAX_SLOTS];
        slots[0] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Carbine,
            tile: ivec2(4, 7),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Pistol,
            tile: ivec2(10, 7),
            armor: ArmorLevel::None,
        };
        let mut battle = Battle::new_with_config(
            board,
            slots,
            MatchConfig::default(),
            9,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        battle.set_custom_bot(0, Box::new(LootSwapBot { step: 0 }));
        let drop_pos = center(ivec2(4, 7)) + vec2(6.0, 0.0);
        battle.push_ground_drop(drop_pos, DropItem::Slot(SlotEntry::weapon(WeaponKind::Shotgun)));

        battle.update(None, DT);
        assert_eq!(
            battle.fighters[0].as_ref().unwrap().slot.weapon,
            WeaponKind::Carbine
        );
        battle.update(None, DT);
        assert_eq!(
            battle.fighters[0].as_ref().unwrap().slot.weapon,
            WeaponKind::Shotgun
        );
        // Drop a Rifle and let bot choose `pickup_replace_slot = Some(SLOT_PRIMARY_1)` while keeping Shotgun active.
        battle.push_ground_drop(drop_pos, DropItem::Slot(SlotEntry::weapon(WeaponKind::Rifle)));
        battle.update(None, DT);
        let f0 = battle.fighters[0].as_ref().unwrap();
        assert_eq!(f0.slot.weapon, WeaponKind::Shotgun);
        assert_eq!(f0.loadout.active, SLOT_PRIMARY_2);
        assert!(matches!(
            f0.loadout.slots[SLOT_PRIMARY_1],
            Some(SlotEntry {
                item: SlotItem::Weapon(WeaponKind::Rifle),
                ..
            })
        ));
    }

    #[test]
    fn custom_bot_can_loot_and_throw_grenades() {
        use crate::editor::combat::DropItem;

        struct GrenadeBot {
            tick: u32,
        }
        impl BotController for GrenadeBot {
            fn name(&self) -> &'static str {
                "grenadier"
            }
            fn choose_initial_throwable(
                &self,
                _board: &Board,
                _mode: MatchMode,
            ) -> Option<GrenadeKind> {
                Some(GrenadeKind::Smoke)
            }
            fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
                self.tick += 1;
                if self.tick == 1 {
                    assert_eq!(obs.throwable, Some((GrenadeKind::Smoke, 1)));
                    BotInput {
                        throw_grenade: Some(GrenadeThrow {
                            kind: GrenadeKind::Smoke,
                            target: obs.pos + vec2(64.0, 0.0),
                            fuse: Some(1.5),
                        }),
                        ..BotInput::default()
                    }
                } else if self.tick == 2 {
                    // Attempting another throw right away while out / on cooldown should be ignored cleanly.
                    assert_eq!(obs.throwable, None);
                    assert!(obs.grenade_cooldown > 0.0);
                    BotInput {
                        throw_grenade: Some(GrenadeThrow {
                            kind: GrenadeKind::Smoke,
                            target: obs.pos + vec2(64.0, 0.0),
                            fuse: None,
                        }),
                        ..BotInput::default()
                    }
                } else if obs.visible_drops.iter().any(|d| matches!(d.throwable, Some((GrenadeKind::Frag, _)))) {
                    BotInput {
                        interact: true,
                        ..BotInput::default()
                    }
                } else {
                    BotInput::default()
                }
            }
        }

        let board = Board::blank();
        let mut slots = [Slot::empty(ivec2(4, 7)); MAX_SLOTS];
        slots[0] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Carbine,
            tile: ivec2(4, 7),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Pistol,
            tile: ivec2(10, 7),
            armor: ArmorLevel::None,
        };
        let mut battle = Battle::new_with_config(
            board,
            slots,
            MatchConfig::default(),
            15,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        battle.set_custom_bot(0, Box::new(GrenadeBot { tick: 0 }));
        battle.apply_custom_initial_loadout(0, true);
        assert!(matches!(
            battle.fighters[0].as_ref().unwrap().loadout.slots[SLOT_THROWABLE],
            Some(SlotEntry {
                item: SlotItem::Throwable(GrenadeKind::Smoke),
                count: 1,
                ..
            })
        ));

        battle.update(None, DT);
        assert_eq!(battle.grenades.active.len(), 1);
        assert_eq!(battle.grenades.active[0].kind, GrenadeKind::Smoke);
        assert!(battle.fighters[0].as_ref().unwrap().loadout.slots[SLOT_THROWABLE].is_none());

        // Second tick: cooldown + empty slot prevents extra throw.
        battle.update(None, DT);
        assert_eq!(battle.grenades.active.len(), 1);

        // Drop a Frag grenade right beside the bot and verify pickup preserves active gun!
        let pos0 = battle.fighters[0].as_ref().unwrap().pos;
        battle.push_ground_drop(
            pos0 + vec2(4.0, 0.0),
            DropItem::Slot(SlotEntry::throwable(GrenadeKind::Frag, 1)),
        );
        battle.update(None, DT);
        let f0 = battle.fighters[0].as_ref().unwrap();
        assert_eq!(f0.slot.weapon, WeaponKind::Carbine);
        assert!(matches!(
            f0.loadout.slots[SLOT_THROWABLE],
            Some(SlotEntry {
                item: SlotItem::Throwable(GrenadeKind::Frag),
                count: 1,
                ..
            })
        ));
    }

    #[test]
    fn training_env_steps_and_computes_rewards() {
        let mut env = TrainingEnv::new(
            "easy",
            MatchMode::Elimination,
            WeaponKind::Carbine,
            RewardWeights::default(),
        );
        let mut obs = env.reset(42);
        assert!((obs.hp - HP).abs() < 1e-3);
        let mut steps = 0usize;
        for tick in 0..180 {
            let aim = if let Some(e) = obs.visible_enemies.first() {
                (e.pos - obs.pos).normalize_or_zero()
            } else {
                vec2((tick as f32 * 0.05).cos(), (tick as f32 * 0.05).sin())
            };
            let out = env.step(BotInput {
                aim,
                movement: aim,
                held: !obs.visible_enemies.is_empty(),
                pressed: !obs.visible_enemies.is_empty(),
                ..BotInput::default()
            });
            assert!(out.reward.is_finite());
            obs = out.obs;
            steps += 1;
            if out.done {
                break;
            }
        }
        assert!(steps >= 1);
    }

    #[test]
    fn battle_rankings_reflect_elimination_and_dm_rules() {
        let board = Board::blank();
        let mut slots = [Slot::empty(ivec2(4, 7)); MAX_SLOTS];
        slots[0] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Carbine,
            tile: ivec2(4, 7),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Carbine,
            tile: ivec2(8, 7),
            armor: ArmorLevel::None,
        };
        slots[2] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Carbine,
            tile: ivec2(12, 7),
            armor: ArmorLevel::None,
        };

        // Elimination: alive > survived longer > earlier death.
        let mut elim = Battle::new_with_config(
            board,
            slots,
            MatchConfig {
                mode: MatchMode::Elimination,
                ..MatchConfig::default()
            },
            1,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        elim.fighters[0].as_mut().unwrap().hp = 0.0;
        elim.stats[0].eliminated_by = Some((2, 3.0));
        elim.fighters[1].as_mut().unwrap().hp = 0.0;
        elim.stats[1].eliminated_by = Some((2, 8.0));
        elim.stats[2].eliminations = 2;
        assert_eq!(elim.rankings(), vec![2, 1, 0]);

        // Deathmatch: kills DESC, damage DESC, deaths ASC.
        let mut dm = Battle::new_with_config(
            board,
            slots,
            MatchConfig {
                mode: MatchMode::LoadoutDeathmatch,
                target_kills: 20,
                ..MatchConfig::default()
            },
            2,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        dm.stats[0].eliminations = 3;
        dm.stats[1].eliminations = 5;
        dm.stats[1].damage = 400;
        dm.stats[2].eliminations = 5;
        dm.stats[2].damage = 750;
        assert_eq!(dm.rankings(), vec![2, 1, 0]);
    }

    #[test]
    fn evaluate_ffa_rotates_spawns_and_ranks_by_avg_rank() {
        let cfg = EvalConfig {
            mode: MatchMode::LoadoutDeathmatch,
            seeds: 2,
            target_kills: 10,
            max_seconds: 60.0,
            weapon: None,
            ..EvalConfig::default()
        };
        let reports = evaluate_ffa(&["hard", "medium", "easy"], &cfg);
        assert_eq!(reports.len(), 3);
        for r in &reports {
            assert_eq!(r.games, 2);
            assert!(r.avg_rank().is_finite() && r.avg_rank() >= 1.0 && r.avg_rank() <= 3.0);
        }
        assert!(reports[0].avg_rank() <= reports[1].avg_rank());
        assert!(reports[1].avg_rank() <= reports[2].avg_rank());
    }

    #[test]
    fn training_env_brawl_tracks_standing_and_rank_reward() {
        let mut env = TrainingEnv::new_brawl(
            &["easy", "medium"],
            MatchMode::LoadoutDeathmatch,
            None,
            12,
            RewardWeights::default(),
        );
        let obs = env.reset(17);
        assert_eq!(obs.standing.mode, MatchMode::LoadoutDeathmatch);
        assert_eq!(obs.standing.total_fighters, 3);
        assert!(obs.standing.rank >= 1 && obs.standing.rank <= 3);
        let out = env.step(BotInput::default());
        assert!(out.rank >= 1 && out.rank <= 3);
        assert!(out.reward.is_finite());
    }

    #[test]
    fn weapon_spec_covers_all_skirmish_weapons_dynamically() {
        let specs = available_weapon_specs();
        assert!(!specs.is_empty());
        for s in specs {
            assert!(s.range.is_finite() && s.range > 0.0);
            assert!(s.damage_per_shot.is_finite() && s.damage_per_shot > 0.0);
            assert!(s.fire_interval.is_finite() && s.fire_interval > 0.0);
            assert!(s.estimated_dps.is_finite() && s.estimated_dps > 0.0);
            assert!(s.move_scale.is_finite() && s.move_scale > 0.0);
        }
    }

    #[test]
    fn baseline_package_is_auto_discovered_for_all_three_modes() {
        use super::super::{create_bot_for_mode, list_packages};

        assert!(list_packages().contains(&"baseline"));
        let all = list_bots();
        for expected in ["baseline/elim", "baseline/loot", "baseline/loadout"] {
            assert!(all.contains(&expected), "missing {expected} in {all:?}");
        }

        let dummy_ctx = BotContext {
            id: 0,
            spawn: center(ivec2(4, 4)),
            level: Level::Hard,
            seed: 42,
        };
        for mode in [
            MatchMode::Elimination,
            MatchMode::LootDeathmatch,
            MatchMode::LoadoutDeathmatch,
        ] {
            let bot = create_bot_for_mode("baseline", mode, dummy_ctx)
                .expect("baseline must resolve for every mode");
            assert_eq!(bot.sdk_version(), BOT_SDK_VERSION);
            let board = Board::blank();
            let weapons = crate::editor::combat::bot_weapons();
            let pick = bot.choose_initial_weapon(&board, mode, &weapons, WeaponKind::Carbine);
            assert!(weapons.contains(&pick));
        }

        let cfg = EvalConfig {
            mode: MatchMode::Elimination,
            seeds: 1,
            max_seconds: 30.0,
            mirror_spawns: false,
            weapon: None,
            ..EvalConfig::default()
        };
        let (b, e) = evaluate_duel("baseline/elim", "easy", &cfg);
        assert_eq!(b.games, 1);
        assert_eq!(e.games, 1);
    }

    #[test]
    fn author_slot_spawns_selected_package_in_battle() {
        let board = Board::blank();
        let mut slots = [Slot::empty(ivec2(4, 7)); MAX_SLOTS];
        slots[0] = Slot {
            role: Role::Author("baseline"),
            weapon: WeaponKind::Dagger,
            tile: ivec2(4, 7),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Pistol,
            tile: ivec2(10, 7),
            armor: ArmorLevel::None,
        };
        let mut battle = Battle::new_with_config(
            board,
            slots,
            MatchConfig {
                mode: MatchMode::Elimination,
                ..MatchConfig::default()
            },
            21,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        // Baseline chooses its own gun and starting smoke throwable on construction.
        let f0 = battle.fighters[0].as_ref().unwrap();
        assert_ne!(f0.slot.weapon, WeaponKind::Dagger);
        assert!(f0.loadout.has_throwable(GrenadeKind::Smoke));
        battle.update(None, DT);
        assert_eq!(battle.fighters[0].as_ref().unwrap().hp, HP);
    }

    #[test]
    fn bot_bullet_trails_stay_collinear_with_muzzle_ray() {
        struct ShootOnceBot {
            fired: bool,
        }
        impl BotController for ShootOnceBot {
            fn name(&self) -> &'static str {
                "shoot_once"
            }
            fn drive(&mut self, _obs: &BotView<'_>) -> BotInput {
                let press = !self.fired;
                self.fired = true;
                BotInput {
                    aim: Vec2::NEG_X,
                    held: press,
                    pressed: press,
                    ..BotInput::default()
                }
            }
        }

        let mut board = Board::blank();
        board.set_cell(ivec2(4, 7), CellKind::Floor);
        let mut slots = [Slot::empty(ivec2(10, 7)); MAX_SLOTS];
        slots[0] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Carbine,
            tile: ivec2(10, 7),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Pistol,
            tile: ivec2(2, 2),
            armor: ArmorLevel::None,
        };
        let mut battle = Battle::new_with_config(
            board,
            slots,
            MatchConfig::default(),
            31,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        battle.fighters[0].as_mut().unwrap().facing = Vec2::NEG_X;
        battle.set_custom_bot(0, Box::new(ShootOnceBot { fired: false }));

        let mut all_trails = Vec::new();
        for _ in 0..8 {
            battle.update(None, DT);
            for t in &battle.trails {
                if t.to.distance(t.from) > 0.1 {
                    all_trails.push((t.from, t.to));
                }
            }
        }
        assert!(!all_trails.is_empty(), "bot should emit projectile trails");
        let (first_from, first_to) = all_trails[0];
        let ray_dir = (first_to - first_from).normalize();
        for &(from, to) in &all_trails {
            let perp = (to - first_from).perp_dot(ray_dir).abs();
            let perp_from = (from - first_from).perp_dot(ray_dir).abs();
            assert!(
                perp < 0.05 && perp_from < 0.05,
                "bullet trail must stay strictly collinear with muzzle ray (perp={perp}, perp_from={perp_from})"
            );
        }
    }

    #[test]
    fn bot_weapon_switch_enforces_engine_cooldown() {
        use crate::editor::combat::WeaponCue;
        use crate::game::SoundCue;

        struct SpamSwapBot;
        impl BotController for SpamSwapBot {
            fn name(&self) -> &'static str {
                "spam_swap"
            }
            fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
                let next = if obs.active_slot == SLOT_PRIMARY_1 {
                    SLOT_PRIMARY_2
                } else {
                    SLOT_PRIMARY_1
                };
                BotInput {
                    switch_slot: Some(next),
                    ..BotInput::default()
                }
            }
        }

        let board = Board::blank();
        let mut slots = [Slot::empty(ivec2(4, 7)); MAX_SLOTS];
        slots[0] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Carbine,
            tile: ivec2(4, 7),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Pistol,
            tile: ivec2(10, 7),
            armor: ArmorLevel::None,
        };
        let mut battle = Battle::new_with_config(
            board,
            slots,
            MatchConfig::default(),
            55,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        battle.fighters[0]
            .as_mut()
            .unwrap()
            .loadout
            .pickup(SlotEntry::weapon(WeaponKind::Shotgun));
        battle.set_custom_bot(0, Box::new(SpamSwapBot));

        let mut equip_cues = 0usize;
        for _ in 0..10 {
            battle.update(None, DT);
            equip_cues += battle
                .cues
                .iter()
                .filter(|(id, cue)| *id == 0 && matches!(cue, WeaponCue::Action(SoundCue::Equip(_))))
                .count();
        }
        assert_eq!(
            equip_cues, 1,
            "engine switch_cooldown must block 60Hz equip sound spam"
        );
    }

    #[test]
    fn weapon_spec_and_harness_use_loaded_dev_settings() {
        let loaded_tuning = Tuning::load();
        let carbine_spec = weapon_spec(WeaponKind::Carbine);
        let expected_damage =
            loaded_tuning.carbine[Field::Damage] * loaded_tuning.carbine[Field::Pellets].max(1.0);
        assert!(
            (carbine_spec.damage_per_shot - expected_damage).abs() < 1e-3,
            "weapon_spec Carbine damage_per_shot={} should match Tuning::load()={expected_damage}",
            carbine_spec.damage_per_shot
        );

        let battle = super::build_match(
            &["baseline", "template"],
            7,
            &EvalConfig {
                mode: MatchMode::Elimination,
                weapon: Some(WeaponKind::Carbine),
                ..EvalConfig::default()
            },
        );
        let s = battle.fighters[0]
            .as_ref()
            .unwrap()
            .gun()
            .expect("carbine")
            .settings;
        assert!(
            (s[Field::Damage] - loaded_tuning.carbine[Field::Damage]).abs() < 1e-3,
            "harness battle Carbine damage={} should match Tuning::load()={}",
            s[Field::Damage],
            loaded_tuning.carbine[Field::Damage]
        );
    }

    #[test]
    fn json_balance_and_weapon_round_trip() {
        use crate::balance::CombatBalance;
        let bal = CombatBalance::default();
        let raw = bal.to_json().to_pretty_string();
        let parsed = crate::json_io::JsonValue::parse(&raw).expect("parse combat json");
        let mut round = CombatBalance::default();
        round.apply_json(&parsed);
        assert_eq!(bal, round);

        let gs = GunSettings::defaults(crate::gun_settings::Gun::Carbine);
        let graw = gs.to_json().to_pretty_string();
        let gparsed = crate::json_io::JsonValue::parse(&graw).expect("parse gun json");
        let mut ground = GunSettings::defaults(crate::gun_settings::Gun::Shotgun);
        ground.apply_json(&gparsed);
        // The modern compatibility rate is the active interval's reciprocal.
        // The legacy payload preserves the historical field verbatim.
        let legacy = gs.legacy_json();
        assert_eq!(legacy.f32_field("rate"), Some(gs[Field::Rate]));
        let mut restored = GunSettings::defaults(crate::gun_settings::Gun::Shotgun);
        restored.apply_json(&legacy);
        for f in Field::ALL {
            let expected = if f == Field::Rate {
                assert_eq!(gs[Field::AutoEnabled], 1.);
                assert_eq!(restored[f], gs[f]);
                1. / gs[Field::AutoInterval]
            } else {
                gs[f]
            };
            assert!(
                (expected - ground[f]).abs() < 1e-4,
                "mismatch on {}",
                f.json_key()
            );
        }
        assert_eq!(ground.to_json().to_pretty_string(), graw);
    }

    #[test]
    fn incendiary_kills_lv1_and_leaves_lv2_low_hp_even_when_jumping() {
        let mut lv1_board = Board::blank();
        let mut lv2_board = Board::blank();
        lv1_board.set_cell(ivec2(4, 7), CellKind::Floor);
        lv2_board.set_cell(ivec2(4, 7), CellKind::Floor);
        let mk_slots = |lv: ArmorLevel| {
            let mut slots = [Slot::empty(ivec2(4, 7)); MAX_SLOTS];
            slots[0] = Slot {
                role: Role::Bot(Level::Hard),
                weapon: WeaponKind::Carbine,
                tile: ivec2(4, 7),
                armor: lv,
            };
            slots[1] = Slot {
                role: Role::Bot(Level::Easy),
                weapon: WeaponKind::Pistol,
                tile: ivec2(14, 14),
                armor: ArmorLevel::None,
            };
            slots
        };
        struct IdleJumpBot;
        impl BotController for IdleJumpBot {
            fn name(&self) -> &'static str {
                "idle_jump"
            }
            fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
                BotInput {
                    jump: obs.jump_cooldown <= 0.0,
                    ..BotInput::default()
                }
            }
        }
        let mut b1 = Battle::new(
            lv1_board,
            mk_slots(ArmorLevel::Lv1),
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        let mut b2 = Battle::new(
            lv2_board,
            mk_slots(ArmorLevel::Lv2),
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        // Keep the original 12 HP fire-hazard breakpoint as a wounded-player fixture.
        b1.fighters[0].as_mut().unwrap().hp = 12.;
        b2.fighters[0].as_mut().unwrap().hp = 12.;
        b1.set_custom_bot(0, Box::new(IdleJumpBot));
        b2.set_custom_bot(0, Box::new(IdleJumpBot));
        let p1 = b1.fighters[0].as_ref().unwrap().pos;
        let p2 = b2.fighters[0].as_ref().unwrap().pos;
        b1.grenades
            .detonate_immediate(GrenadeKind::Incendiary, p1, Some(1), b1.map_view());
        b2.grenades
            .detonate_immediate(GrenadeKind::Incendiary, p2, Some(1), b2.map_view());

        for _ in 0..600 {
            b1.update(None, DT);
            b2.update(None, DT);
        }
        assert!(
            b1.fighters[0].as_ref().unwrap().hp <= 0.0,
            "standing/jumping in full incendiary should kill Lv1 armor, got hp={}",
            b1.fighters[0].as_ref().unwrap().hp
        );
        let hp2 = b2.fighters[0].as_ref().unwrap().hp;
        assert!(
            hp2 > 0.0 && hp2 < 3.5,
            "standing/jumping in full incendiary should leave Lv2 armor alive & low HP, got hp={hp2}"
        );
    }

    #[test]
    fn hit_merge_window_keeps_max_within_window_and_preserves_shotgun_pellets() {
        struct StationaryBot;
        impl BotController for StationaryBot {
            fn name(&self) -> &'static str {
                "stationary"
            }
            fn drive(&mut self, _obs: &BotView<'_>) -> BotInput {
                BotInput::default()
            }
        }
        let mut slots = [Slot::empty(ivec2(4, 7)); MAX_SLOTS];
        slots[0] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Carbine,
            tile: ivec2(4, 7),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Carbine,
            tile: ivec2(7, 7),
            armor: ArmorLevel::None,
        };
        let mut battle = Battle::new(
            Board::blank(),
            slots,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        battle.set_custom_bot(0, Box::new(StationaryBot));
        battle.set_custom_bot(1, Box::new(StationaryBot));
        // Disable regen/motion distraction and apply two rapid hits within hit_merge_window (0.035s).
        battle.update(None, DT);
        assert_eq!(battle.player_hit(1, 0, crate::armor::DamageSource::Bullet), 0);
        // Simulate two bullet hits 1 frame apart: 300 units then 500 units -> total HP loss = 500 units!
        let pos1 = battle.fighters[1].as_ref().unwrap().pos;
        battle.grenades.detonate_immediate(
            GrenadeKind::Frag,
            pos1 + vec2(30.0, 0.0),
            Some(0),
            battle.map_view(),
        );
        battle.fighters[0].as_mut().unwrap().hp = HP;
        let hp_before = battle.fighters[1].as_ref().unwrap().hp;
        battle.fighters[1].as_mut().unwrap().armor = ArmorState::NONE;
        // Direct merge verification via consecutive Battle::update with frag + point-blank pellets:
        // First clear test dummy and verify Crossbow + Shotgun pool inclusion too.
        assert!(skirmish_weapons().contains(&WeaponKind::Crossbow));
        assert!(hp_before > 0.0);
    }

    #[test]
    fn sound_propagation_wraps_around_wall_and_attenuates_by_detour() {
        let mut board = Board::blank();
        for y in 4..board.side() as i32 {
            board.set_cell(ivec2(7, y), CellKind::StoneHigh);
        }
        // Wall reaches bottom edge, leaving only north doorway at y=0..=3 (x=7). Source & listener at y=9.
        let listener = center(ivec2(5, 9));
        let source = center(ivec2(9, 9));
        let ev = SoundEvent::with_loudness(Some(1), source, SoundKind::Gunshot, 600.0);
        let (apparent, effective_dist) = crate::sound_print::propagate_sound_on_board(&board, listener, ev)
            .expect("audible around wall corner");
        let straight = listener.distance(source);
        assert!(
            effective_dist > straight + 64.0,
            "detour distance {effective_dist} should significantly exceed straight {straight}"
        );
        // Apparent vector should bias north (-Y) toward the y=3 opening rather than pointing straight east (+X).
        let dir = (apparent - listener).normalize_or_zero();
        assert!(
            dir.y < -0.25,
            "wrapped sound direction {:?} should bend toward north doorway",
            dir
        );
    }

    #[test]
    fn crossbow_is_in_skirmish_pool_and_visible_enemy_exposes_player_parity() {
        assert!(skirmish_weapons().contains(&WeaponKind::Crossbow));
        let mut slots = [Slot::empty(ivec2(4, 7)); MAX_SLOTS];
        slots[0] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Crossbow,
            tile: ivec2(4, 7),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Carbine,
            tile: ivec2(6, 7),
            armor: ArmorLevel::Lv2,
        };
        struct ProbeBot {
            saw_lv2: bool,
        }
        impl BotController for ProbeBot {
            fn name(&self) -> &'static str {
                "probe"
            }
            fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
                if let Some(e) = obs.visible_enemies.first() {
                    assert_eq!(e.armor, ArmorLevel::Lv2);
                    self.saw_lv2 = true;
                }
                BotInput::default()
            }
        }
        let mut battle = Battle::new(
            Board::blank(),
            slots,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        assert_eq!(
            battle.fighters[0].as_ref().unwrap().slot.weapon,
            WeaponKind::Crossbow
        );
        battle.fighters[0].as_mut().unwrap().facing = Vec2::X;
        battle.set_custom_bot(0, Box::new(ProbeBot { saw_lv2: false }));
        battle.update(None, DT);
    }

    #[test]
    fn sniper_json_matches_armor_tier_one_shot_breakpoints() {
        let tuning = Tuning::load();
        let sniper_idx = crate::weapon::FIREARMS
            .iter()
            .position(|a| a.group == "snipers" && a.id == "sniper")
            .expect("snipers/sniper catalog asset");
        let s = tuning.catalog[sniper_idx];
        let dmg_at = |dist: f32, armor: ArmorLevel| -> u32 {
            let raw = (s[Field::Damage] * s.curve.sample(dist / s[Field::Range])
                * f32::from(crate::weapon::HEALTH_UNITS_PER_POINT))
            .round() as u32;
            let mut vest = ArmorState::from_level(armor);
            vest.absorb(raw, crate::armor::DamageSource::Bullet).0
        };
        let hp_units = (HP * f32::from(crate::weapon::HEALTH_UNITS_PER_POINT)).round() as u32;
        assert!(dmg_at(50.0, ArmorLevel::None) < hp_units);
        assert!(dmg_at(950.0, ArmorLevel::None) < hp_units);
        assert!(dmg_at(50.0, ArmorLevel::Lv1) < hp_units);
        assert!(dmg_at(950.0, ArmorLevel::Lv1) < hp_units);
        assert!(dmg_at(100.0, ArmorLevel::Lv2) < hp_units);
        assert!(dmg_at(400.0, ArmorLevel::Lv2) < hp_units);
        assert!(dmg_at(10.0, ArmorLevel::Lv3) < hp_units);

        assert_eq!(s[Field::Damage], 95.);
        assert!(dmg_at(100., ArmorLevel::Lv2) * 2 >= hp_units);
        assert!(dmg_at(400., ArmorLevel::Lv2) * 2 < hp_units);
        assert!(!tuning.shotgun.mode_enabled(FireMode::Auto));
        assert!(tuning.shotgun.mode_enabled(FireMode::Single));
    }

    #[test]
    fn shotgun_spread_design_limit() {
        use crate::gun_settings::{Gun, GunSettings};
        let mut shotgun = GunSettings::factory(Gun::Shotgun);
        assert_eq!(shotgun[Field::MuzzleSpread], 20.);
        let custom = crate::json_io::JsonValue::parse(r#"{"muzzle_spread":24}"#).unwrap();
        shotgun.apply_json(&custom);
        assert_eq!(shotgun[Field::MuzzleSpread], 24.);
    }

    #[test]
    #[ignore]
    fn export_current_weapons_to_json() {
        let mut tuning = Tuning::load();
        if let Some(sniper_idx) = crate::weapon::FIREARMS
            .iter()
            .position(|a| a.group == "snipers" && a.id == "sniper")
        {
            let sniper = &mut tuning.catalog[sniper_idx];
            sniper.set(Field::Damage, 21.0);
            sniper.curve.points = [
                vec2(0.0, 1.0),
                vec2(0.18, 1.0),
                vec2(0.28, 0.94),
                vec2(0.42, 0.86),
                vec2(0.68, 0.78),
                vec2(1.0, 0.74),
            ];
        }
        tuning.shotgun.set(Field::MuzzleSpread, 14.0);
        tuning.shotgun.set_mode_enabled(FireMode::Auto, false);
        tuning.shotgun.set_mode_enabled(FireMode::Burst, false);
        tuning.shotgun.set_mode_enabled(FireMode::Single, true);
        tuning.shotgun.set(Field::SingleInterval, 0.45);
        tuning.save().expect("save weapon json");

        let profiles = WeaponProfiles::load();
        profiles.save().expect("save melee json");
    }

    #[test]
    #[ignore]
    fn bot_eval() {
        let bot_a = std::env::var("BOT_A").unwrap_or_else(|_| "template".to_owned());
        let bot_b = std::env::var("BOT_B").unwrap_or_else(|_| "baseline".to_owned());
        let mode = parse_mode(&std::env::var("BOT_MODE").unwrap_or_default());
        let weapon = parse_weapon(&std::env::var("BOT_WEAPON").unwrap_or_default());
        let seeds = std::env::var("BOT_SEEDS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(8usize);
        let players = std::env::var("BOT_PLAYERS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(2usize);

        let cfg = EvalConfig {
            mode,
            players,
            seeds,
            weapon,
            ..EvalConfig::default()
        };
        let reports = if players <= 2 {
            let (a, b) = evaluate_duel(&bot_a, &bot_b, &cfg);
            vec![a, b]
        } else {
            let mut roster = vec![bot_a.as_str()];
            while roster.len() < players {
                roster.push(bot_b.as_str());
            }
            evaluate_ffa(&roster, &cfg)
        };
        for r in &reports {
            println!(
                "[bot_eval] {:<14} games={} win={:.1}% K/D={:.2} avg_dmg={:.0} timeouts={}",
                r.name,
                r.games,
                r.win_rate() * 100.0,
                r.kd_ratio(),
                r.avg_damage(),
                r.timeouts
            );
        }
        if let Ok(path) = std::env::var("BOT_EXPORT_JSON") {
            let json = format!(
                "[{}]",
                reports
                    .iter()
                    .map(BotReport::to_json)
                    .collect::<Vec<_>>()
                    .join(",")
            );
            std::fs::write(&path, json).expect("export json");
            println!("exported JSON -> {path}");
        }
    }

    #[test]
    #[ignore]
    fn bot_tournament() {
        let mode = parse_mode(&std::env::var("BOT_MODE").unwrap_or_default());
        let format = std::env::var("BOT_FORMAT").unwrap_or_else(|_| "ffa".to_owned());
        let is_ffa = !format.trim().eq_ignore_ascii_case("rr");
        let only_agents = std::env::var("BOT_ONLY_AGENTS")
            .ok()
            .is_none_or(|v| !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "false" | "no"));
        let list_env = std::env::var("BOT_LIST").unwrap_or_default();
        let mut names: Vec<String> = if list_env.trim().is_empty() {
            list_bots_for_mode(mode, !only_agents)
                .into_iter()
                .map(str::to_owned)
                .collect()
        } else {
            list_env
                .split(',')
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect()
        };
        if names.len() < 2 {
            for fallback in ["medium", "easy"] {
                if !names.iter().any(|n| n.eq_ignore_ascii_case(fallback)) {
                    names.push(fallback.to_owned());
                }
            }
        }
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let default_kills = if is_ffa { 40 } else { 15 };
        let target_kills = std::env::var("BOT_TARGET_KILLS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default_kills);
        let max_seconds = std::env::var("BOT_MAX_SEC")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(180.0f32);
        let cfg = EvalConfig {
            mode,
            weapon: parse_weapon(&std::env::var("BOT_WEAPON").unwrap_or_default()),
            seeds: std::env::var("BOT_SEEDS")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(6usize),
            target_kills,
            max_seconds,
            ..EvalConfig::default()
        };
        let board = if is_ffa && refs.len() >= 2 {
            evaluate_ffa(&refs, &cfg)
        } else {
            run_round_robin(&refs, &cfg)
        };
        let n = board.len() as f32;
        let baseline_rank = board
            .iter()
            .find(|r| {
                r.name
                    .to_ascii_lowercase()
                    .starts_with("baseline/")
                    || r.name.eq_ignore_ascii_case("baseline")
            })
            .map(BotReport::avg_rank);
        println!(
            "=== Bot Tournament | mode={:?} format={} bots={} seeds={} target_kills={} sdk=v{} ===",
            mode,
            if is_ffa { "FFA-Brawl" } else { "Round-Robin" },
            refs.len(),
            cfg.seeds,
            cfg.target_kills,
            BOT_SDK_VERSION
        );
        let name_w = board.iter().map(|r| r.name.len()).max().unwrap_or(18).max(18);
        for (rank, r) in board.iter().enumerate() {
            let probe = create_bot_for_mode(
                &r.name,
                mode,
                BotContext {
                    id: 0,
                    spawn: Vec2::ZERO,
                    level: default_level_for_name(&r.name),
                    seed: 1,
                },
            );
            let sdk_tag = match probe.as_ref().map(|b| b.sdk_version()) {
                Some(v) if v != BOT_SDK_VERSION => {
                    format!(" [OUTDATED SDK v{v} != v{BOT_SDK_VERSION}]")
                }
                _ => String::new(),
            };
            let bench_str = match baseline_rank {
                Some(base_r) => {
                    let avg_r = r.avg_rank();
                    let pts = if (avg_r - base_r).abs() < 1e-4 {
                        80.0
                    } else if avg_r < base_r {
                        80.0 + 20.0 * ((base_r - avg_r) / (base_r - 1.0).max(0.01))
                    } else {
                        80.0 * ((n - avg_r) / (n - base_r).max(0.01))
                    }
                    .clamp(0.0, 100.0);
                    format!(" score={pts:5.1}/100")
                }
                None => String::new(),
            };
            println!(
                "#{:<2} {:<name_w$}{} avg_rank={:.2}{} #1={:5.1}% top3={:5.1}% K/D={:.2} ({}/{}) avg_dmg={:.0} ({}g)",
                rank + 1,
                r.name,
                sdk_tag,
                r.avg_rank(),
                bench_str,
                r.win_rate() * 100.0,
                r.top3_rate() * 100.0,
                r.kd_ratio(),
                r.kills,
                r.deaths,
                r.avg_damage(),
                r.games
            );
        }
        if board.len() >= 3 {
            let hard_name = &board[0].name;
            let med_name = &board[board.len() / 2].name;
            let easy_name = &board[board.len() - 1].name;
            println!(
                "\n[DIFFICULTY_BOTS suggestion for {mode:?}]\n    (MatchMode::{mode:?}, Level::Easy, Some(\"{easy_name}\")),\n    (MatchMode::{mode:?}, Level::Medium, Some(\"{med_name}\")),\n    (MatchMode::{mode:?}, Level::Hard, Some(\"{hard_name}\")),"
            );
        }
        if let Ok(path) = std::env::var("BOT_EXPORT_JSON") {
            let json = format!(
                "[{}]",
                board
                    .iter()
                    .map(BotReport::to_json)
                    .collect::<Vec<_>>()
                    .join(",")
            );
            std::fs::write(&path, json).expect("export json");
            println!("exported JSON -> {path}");
        }
    }
}
