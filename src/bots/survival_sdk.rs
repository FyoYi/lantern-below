//! Pluggable Survival Battle Royale Bot SDK for *Lantern Below* (灯下遗迹).
//!
//! Drop a single Rust file `bots/survival/<bot_name>.rs` (or a folder `bots/survival/<pkg>/mod.rs`)
//! exporting:
//! ```ignore
//! use crate::bots::survival_sdk::*;
//!
//! pub(crate) fn profile() -> SurvivalBotProfile {
//!     SurvivalBotProfile {
//!         display_name: "Neon-Phantom",
//!         skin: HeroSkin::GeminiBig,
//!         author: "YourAI",
//!         tagline: "Aggressive pincer & airdrop hunter",
//!     }
//! }
//!
//! pub(crate) fn factory(ctx: SurvivalBotContext) -> Box<dyn SurvivalBotController> {
//!     Box::new(MyBot::new(ctx))
//! }
//! ```
//! `build.rs` auto-discovers every bot in `bots/survival/` at compile time — zero engine edits needed!
//! Discovered bots automatically join live 24-contestant Solo & Online Survival matches with their
//! declared `HeroSkin` and `display_name` (and form cohesive enemy AI clans in Duo/Squad modes).

#![allow(dead_code)]

#[allow(unused_imports)]
pub(crate) use crate::ammo::AmmoCaliber;
#[allow(unused_imports)]
pub(crate) use crate::armor::{ArmorLevel, ArmorState};
#[allow(unused_imports)]
pub(crate) use crate::attachments::{AttachmentKind, AttachmentSlot, WeaponAttachments};
#[allow(unused_imports)]
pub(crate) use crate::bots::sdk::{
    WeaponSpec, available_weapon_specs, weapon_class, weapon_spec,
};
#[allow(unused_imports)]
pub(crate) use crate::editor::ai::{BotInput, WeaponClass};
#[allow(unused_imports)]
pub(crate) use crate::editor::board::{
    Board, CellKind, MAX_SLOTS, RADIUS, SIDE, TILE, cell, center, index,
};
#[allow(unused_imports)]
pub(crate) use crate::editor::combat::{
    DropItem, INTERACT_RADIUS, Level, Role, TeamPreset, max_hp,
};
#[allow(unused_imports)]
pub(crate) use crate::editor::combat::guards;
#[allow(unused_imports)]
pub(crate) use crate::editor::combat::survival::airlift::{
    ARM_DELAY, AUTO_OPEN, ALTITUDE, DURATION as AIRLIFT_DURATION, Flight, Jumper, Phase as AirliftPhase,
    Stick,
    navigation::{Course, Strategy as DropStrategy},
};
#[allow(unused_imports)]
pub(crate) use crate::editor::delta::Survey;
#[allow(unused_imports)]
pub(crate) use crate::editor::fog::{self, SmokeOccluder};
#[allow(unused_imports)]
pub(crate) use crate::grenade::{
    COMBAT_SLOTS, FRAG_RADIUS, GrenadeKind, MAX_THROW_RANGE, SLOT_PRIMARY_1, SLOT_PRIMARY_2,
    SLOT_SIDEARM, SLOT_THROWABLE, SMOKE_RADIUS, SlotEntry, SlotItem, is_sidearm_weapon,
};
#[allow(unused_imports)]
pub(crate) use crate::gun_settings::{Field, FireMode};
#[allow(unused_imports)]
pub(crate) use crate::hero::HeroSkin;
#[allow(unused_imports)]
pub(crate) use crate::inventory::{BackpackKind, InvItemKind, Medicine, Treatment};
#[allow(unused_imports)]
pub(crate) use crate::sim_math::{IVec2, Vec2, ivec2, vec2};
#[allow(unused_imports)]
pub(crate) use crate::sound_print::{SoundEvent, SoundKind};
#[allow(unused_imports)]
pub(crate) use crate::weapon::{HEALTH_UNITS_PER_POINT, WeaponKind};

use std::collections::{BinaryHeap, HashMap};

pub(crate) const SURVIVAL_SDK_VERSION: u32 = 1;

/// Visual identity & metadata declared by each pluggable Survival bot.
#[derive(Clone, Copy, Debug)]
pub struct SurvivalBotProfile {
    /// Name shown in killfeed, scoreboard, and spectator view (keep concise, <= 14 chars).
    pub display_name: &'static str,
    /// Character sprite / avatar (`Default`, `GeminiBig`, `GeminiSmall`, `GptAstra`, `MiniMax`).
    pub skin: HeroSkin,
    /// Author / model credit.
    pub author: &'static str,
    /// Short tactical description.
    pub tagline: &'static str,
}

/// Initialization context passed once per match when spawning a Survival bot instance.
#[derive(Clone, Copy, Debug)]
pub struct SurvivalBotContext {
    pub slot: usize,
    pub team: u8,
    pub seed: u64,
    pub preset: TeamPreset,
    pub survey: Survey,
}

/// Static public building approach information (never reveals actual loot or occupants).
#[derive(Clone, Copy, Debug)]
pub struct HouseSite {
    pub index: usize,
    pub home: Vec2,
    pub door: Vec2,
    pub pad: Vec2,
}

/// Current storm / safe-zone telemetry.
#[derive(Clone, Copy, Debug)]
pub struct ZoneInfo {
    pub stage: usize,
    pub center: Vec2,
    pub radius: f32,
    pub target: Vec2,
    pub next_radius: f32,
    pub seconds_left: f32,
    pub moving: bool,
    pub damage_dps: u32,
}

/// Fairly observed hostile actor (only populated if inside 120° FOV + LOS + unsmoked + unconcealed).
#[derive(Clone, Copy, Debug)]
pub struct SurvivalEnemy {
    pub slot: usize,
    pub team: u8,
    pub pos: Vec2,
    pub vel: Vec2,
    pub hp: f32,
    pub armor: ArmorLevel,
    pub weapon: Option<WeaponKind>,
    pub reloading: bool,
    pub is_guard: bool,
}

/// Living squadmate state (Duo / Squad modes).
#[derive(Clone, Copy, Debug)]
pub struct SurvivalAlly {
    pub slot: usize,
    pub pos: Vec2,
    pub vel: Vec2,
    pub hp: f32,
    pub armor: ArmorLevel,
    pub weapon: Option<WeaponKind>,
    pub armed: bool,
    pub using_med: bool,
    pub last_hurt: f32,
    pub in_air: bool,
}

/// Custom lightweight squad radio packet broadcast between teammates on the same team.
/// Bots can define their own `tag` meanings (e.g. `1 = FocusFire`, `2 = FlankLeft`, `3 = NeedBackup`).
#[derive(Clone, Copy, Debug, Default)]
pub struct SquadRadio {
    pub sender: usize,
    pub tag: u32,
    pub target_slot: Option<usize>,
    pub p0: Vec2,
    pub p1: Vec2,
}

/// Ground loot drop visible within local vicinity (`<= 380px`).
#[derive(Clone, Copy, Debug)]
pub struct SurvivalDrop {
    pub id: u32,
    pub pos: Vec2,
    pub item: DropItem,
    /// True if within pickup reach AND unobstructed LOS (`loot_reachable`).
    pub reachable: bool,
    pub from_death_crate: bool,
}

/// Active nearby explosive or fire hazard.
#[derive(Clone, Copy, Debug)]
pub struct SurvivalHazard {
    pub pos: Vec2,
    pub radius: f32,
    pub is_fire: bool,
    pub fuse_left: f32,
}

/// Nearby hostile projectile streaking through the air (`<= 200px`).
#[derive(Clone, Copy, Debug)]
pub struct SurvivalBullet {
    pub owner: usize,
    pub pos: Vec2,
    pub dir: Vec2,
    pub speed: f32,
}

/// Read-only view provided once when the transport plane launches (`plan_drop`).
pub struct AirliftPlanView<'a> {
    pub slot: usize,
    pub team: u8,
    pub seed: u64,
    pub survey: Survey,
    pub board: &'a Board,
    pub flight: &'a Flight,
    pub homes: &'a [HouseSite],
    /// Already-chosen landing pads of same-team squadmates (useful to drop in the same compound!).
    pub ally_targets: &'a [Vec2],
}

/// Read-only view provided each tick while the bot is in the transport plane or parachuting.
pub struct AirliftView<'a> {
    pub slot: usize,
    pub team: u8,
    pub dt: f32,
    pub flight: &'a Flight,
    pub jumper: Jumper,
    pub planned_target: Option<Vec2>,
    pub board: &'a Board,
}

/// Complete, fair player-equivalent ground observation passed at up to 60 Hz.
pub struct SurvivalView<'a> {
    pub slot: usize,
    pub team: u8,
    pub time: f32,
    pub dt: f32,
    pub alive_contestants: usize,
    pub survey: Survey,
    pub board: &'a Board,
    pub homes: &'a [HouseSite],

    // Self physical & combat state
    pub pos: Vec2,
    pub vel: Vec2,
    pub facing: Vec2,
    pub hp: f32,
    pub max_hp: f32,
    pub armor: ArmorState,
    pub backpack: Option<BackpackKind>,
    pub remaining_bag_capacity: u16,
    pub lift: f32,
    pub burning: bool,
    pub in_deep_water: bool,
    pub in_shallow_water: bool,
    pub on_ice: bool,
    pub smoke_blind: bool,
    pub last_hurt: f32,
    pub last_hurt_dir: Option<Vec2>,

    // Meds, boost, weapons & ammo
    pub using_med: Option<Medicine>,
    pub boost: u16,
    pub boost_tier: u8,
    pub loadout_slots: [Option<SlotEntry>; COMBAT_SLOTS],
    pub active_slot: usize,
    pub active_weapon: Option<WeaponKind>,
    pub mag_rounds: Option<(u8, u8)>,
    pub reloading: bool,
    pub ammo_by_caliber: [u16; 6],
    pub med_counts: [u8; 3],       // [Bandage, Kit, Drink]
    pub throwable_counts: [u8; 3], // [Frag, Smoke, Incendiary]

    // Zone & fair perception
    pub zone: ZoneInfo,
    pub visible_enemies: &'a [SurvivalEnemy],
    pub teammates: &'a [SurvivalAlly],
    pub squad_inbox: &'a [SquadRadio],
    pub visible_drops: &'a [SurvivalDrop],
    pub landed_airdrops: &'a [Vec2],
    pub hazards: &'a [SurvivalHazard],
    pub incoming_bullets: &'a [SurvivalBullet],
    pub nearby_doors: &'a [(IVec2, bool)], // (tile, is_closed)
    pub smokes: &'a [SmokeOccluder],
}

impl<'a> SurvivalView<'a> {
    /// Returns total carried reserve ammo for `caliber`.
    pub fn ammo_count(&self, caliber: AmmoCaliber) -> u16 {
        self.ammo_by_caliber
            .get(caliber.index())
            .copied()
            .unwrap_or(0)
    }

    pub fn med_count(&self, med: Medicine) -> u8 {
        self.med_counts[med as usize]
    }

    pub fn throwable_count(&self, kind: GrenadeKind) -> u8 {
        self.throwable_counts[kind as usize]
    }

    /// True if at least one carried firearm has rounds in its magazine or reserve ammo.
    pub fn has_loaded_firearm(&self) -> bool {
        for s in [SLOT_PRIMARY_1, SLOT_PRIMARY_2, SLOT_SIDEARM] {
            let Some(entry) = self.loadout_slots[s] else {
                continue;
            };
            let SlotItem::Weapon(w) = entry.item else {
                continue;
            };
            let Some(cal) = AmmoCaliber::for_weapon(w) else {
                continue;
            };
            let mag = if s == self.active_slot {
                self.mag_rounds.map_or(0, |(r, _)| r)
            } else {
                entry.ammo.unwrap_or(0)
            };
            if mag > 0 || self.ammo_count(cal) > 0 {
                return true;
            }
        }
        false
    }
}

/// Authoritative per-tick action returned by a custom Survival bot.
#[derive(Clone, Copy, Default)]
pub struct SurvivalAction {
    /// Standard movement, aim, fire, ADS, reload, jump, sprint, and slot switch controls.
    pub input: BotInput,
    /// When `true`, automatically picks up beneficial gear in reach using smart Battle Royale rules
    /// (unless `loot_ids` specifies explicit drop IDs to pick up instead).
    pub auto_loot: bool,
    /// Optional explicit ground drop IDs to pick up this tick (must be `reachable`).
    pub loot_ids: [Option<u32>; 4],
    /// Optional house door tile within 44px to open or close.
    pub toggle_door: Option<IVec2>,
    /// Start using a medical item from inventory (Bandage / Kit / Energy Drink).
    pub use_med: Option<Medicine>,
    /// Explicitly cancel an in-progress medical treatment.
    pub cancel_med: bool,
    /// Throw a grenade from belt or bag toward world target position.
    pub throw_grenade: Option<(GrenadeKind, Vec2)>,
    /// Optional tactical radio broadcast delivered to all living teammates next tick.
    pub radio: Option<SquadRadio>,
}

/// Main trait implemented by every drop-in Survival Battle Royale bot in `bots/survival/`.
pub trait SurvivalBotController: Send {
    fn sdk_version(&self) -> u32 {
        SURVIVAL_SDK_VERSION
    }

    fn profile(&self) -> SurvivalBotProfile;

    /// Optional custom landing-site selector when the transport plane starts.
    /// Return `None` to use the engine's default dispersed compound planner.
    fn plan_drop(&mut self, _ctx: &AirliftPlanView<'_>) -> Option<Vec2> {
        None
    }

    /// Optional custom parachute / skydiving controller.
    /// Default implementation flies precisely toward `obs.planned_target` using `Course::plan`.
    fn drive_airlift(&mut self, obs: &AirliftView<'_>) -> Stick {
        default_airlift_stick(obs)
    }

    /// Main 60 Hz ground tactical decision function (keep fast: target `< 150 µs/tick`).
    fn drive_ground(&mut self, obs: &SurvivalView<'_>) -> SurvivalAction;

    /// Called when an acoustic event (gunshot, footsteps, door, explosion) reaches this bot.
    fn on_sound(&mut self, _event: SoundEvent, _my_pos: Vec2) {}

    /// Called when this bot takes combat damage (`from_dir` points along projectile travel).
    fn on_hit(&mut self, _from_dir: Vec2, _my_pos: Vec2, _damage: u32) {}
}

/// Default precision parachute controller toward `obs.planned_target`.
pub(crate) fn default_airlift_stick(obs: &AirliftView<'_>) -> Stick {
    let target = obs.planned_target.unwrap_or_else(|| {
        Vec2::from_array(obs.flight.from).lerp(Vec2::from_array(obs.flight.to), 0.5)
    });
    match obs.jumper.phase {
        AirliftPhase::Cabin => {
            let course = Course::plan(obs.flight, obs.jumper, target);
            let jump = course.entry.is_some() && course.wait <= 0.15;
            Stick {
                axis: Vec2::ZERO,
                aim: None,
                jump,
                dive: false,
            }
        }
        AirliftPhase::Freefall => {
            let delta = target - obs.jumper.pos() - Vec2::from_array(obs.jumper.velocity) * 0.12;
            let axis = delta.clamp_length_max(52.0) / 52.0;
            let course = Course::plan(obs.flight, obs.jumper, target);
            let early_open = course.strategy == DropStrategy::Glide
                && obs.jumper.elapsed >= ARM_DELAY + 0.08
                && delta.length() > TILE * 10.0;
            let dive = course.strategy == DropStrategy::Dive || delta.length() < TILE * 4.0;
            Stick {
                axis,
                aim: None,
                jump: early_open,
                dive,
            }
        }
        AirliftPhase::Canopy => {
            let delta = target - obs.jumper.pos() - Vec2::from_array(obs.jumper.velocity) * 0.10;
            let axis = delta.clamp_length_max(46.0) / 46.0;
            Stick {
                axis,
                aim: None,
                jump: false,
                dive: delta.length() < TILE * 3.5,
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Shared Navigation & Geometry Helpers for Custom Survival Bots
// ---------------------------------------------------------------------------

pub(crate) fn bot_walkable(b: &Board, t: IVec2) -> bool {
    if !b.in_bounds(t) || t.min_element() < 2 || t.max_element() >= b.side() as i32 - 2 {
        return false;
    }
    if b.material_is(t, b'd') {
        return true;
    }
    let p = center(t);
    !b.wall(t) && !b.blocked(p, RADIUS) && !b.deep(p)
}

pub(crate) fn snap_walkable(b: &Board, t: IVec2) -> Option<IVec2> {
    if bot_walkable(b, t) {
        return Some(t);
    }
    for r in 1i32..=10 {
        for dx in -r..=r {
            let dy = r - dx.abs();
            for sy in [-dy, dy] {
                let q = t + ivec2(dx, sy);
                if bot_walkable(b, q) {
                    return Some(q);
                }
            }
        }
    }
    None
}

pub(crate) fn has_los(b: &Board, from: Vec2, to: Vec2) -> bool {
    fog::has_line_of_sight(b, from, to, false)
}

/// Fast bounded cardinal A* with automatic sub-goal projection (safe for 384×384 maps).
/// Returns tiles in reverse order (pop `.last()` to walk step-by-step).
pub(crate) fn survival_astar(
    b: &Board,
    start: IVec2,
    raw_goal: IVec2,
    max_nodes: usize,
) -> Vec<IVec2> {
    let cap = max_nodes.clamp(64, 1600);
    let mut goal = raw_goal;
    let diff = (raw_goal - start).as_vec2();
    let dist = diff.length();
    if dist < 1.2 {
        return Vec::new();
    }
    if dist > 22.0 {
        let step = start.as_vec2() + diff.normalize() * 22.0;
        goal = ivec2(step.x.round() as i32, step.y.round() as i32);
    }
    let Some(goal) = snap_walkable(b, goal) else {
        return Vec::new();
    };
    if goal == start {
        return Vec::new();
    }

    use std::cmp::Reverse;
    let mut parent: HashMap<IVec2, (IVec2, i32)> = HashMap::with_capacity(256);
    parent.insert(start, (start, 0));
    let mut open = BinaryHeap::with_capacity(256);
    let h0 = (goal.x - start.x).abs() + (goal.y - start.y).abs();
    open.push(Reverse((h0, 0i32, start.x, start.y)));

    let mut best_node = start;
    let mut best_h = h0;

    while let Some(Reverse((_, neg_g, x, y))) = open.pop() {
        let t = ivec2(x, y);
        let g = -neg_g;
        if parent.get(&t).is_none_or(|p| p.1 != g) {
            continue;
        }
        let h = (goal.x - t.x).abs() + (goal.y - t.y).abs();
        if h < best_h {
            best_h = h;
            best_node = t;
        }
        if t == goal {
            best_node = t;
            break;
        }
        if parent.len() >= cap {
            break;
        }
        for d in [IVec2::X, IVec2::Y, -IVec2::X, -IVec2::Y] {
            let q = t + d;
            if !bot_walkable(b, q) {
                continue;
            }
            let step_cost = if b.material_is(q, b'd') {
                3
            } else if b.shallow(center(q)) {
                5
            } else if b.ice(q) {
                3
            } else {
                2
            };
            let next_g = g + step_cost;
            if parent.get(&q).is_none_or(|p| p.1 > next_g) {
                parent.insert(q, (t, next_g));
                let qh = ((goal.x - q.x).abs() + (goal.y - q.y).abs()) * 2;
                open.push(Reverse((next_g + qh, -next_g, q.x, q.y)));
            }
        }
    }

    if best_node == start {
        return Vec::new();
    }
    let mut route = Vec::new();
    let mut cur = best_node;
    while cur != start {
        route.push(cur);
        cur = parent[&cur].0;
    }
    route
}

// ---------------------------------------------------------------------------
// Auto-Discovered Survival Bot Registry (`bots/survival/`)
// ---------------------------------------------------------------------------

pub(crate) type SurvivalProfileFn = fn() -> SurvivalBotProfile;
pub(crate) type SurvivalFactoryFn = fn(SurvivalBotContext) -> Box<dyn SurvivalBotController>;

#[derive(Clone, Copy)]
pub struct SurvivalBotEntry {
    pub id: &'static str,
    pub profile: SurvivalProfileFn,
    pub factory: SurvivalFactoryFn,
}

include!(concat!(env!("OUT_DIR"), "/generated_survival_agents.rs"));

/// Lists all pluggable Survival bots auto-discovered under `bots/survival/`.
pub fn list_survival_bots() -> &'static [SurvivalBotEntry] {
    SURVIVAL_BOTS
}

/// Finds a pluggable Survival bot by its filename/folder ID (case-insensitive).
pub fn find_survival_bot(id: &str) -> Option<&'static SurvivalBotEntry> {
    let needle = id.trim();
    SURVIVAL_BOTS
        .iter()
        .find(|e| e.id.eq_ignore_ascii_case(needle))
}

/// Deterministically chooses which pluggable Survival bot (or `None` for built-in Hard AI)
/// drives a given `(slot, team)` in a live Survival match so every dropped-in custom bot
/// appears naturally and enemy Duo/Squad teams share one coherent AI brain!
pub fn pick_survival_bot_for_seat(
    slot: usize,
    team: u8,
    preset: TeamPreset,
    seed: u64,
) -> Option<&'static SurvivalBotEntry> {
    let entries = list_survival_bots();
    if entries.is_empty() {
        return None;
    }
    // Include built-in Hard AI as 1 extra contender in the rotation pool so matches mix
    // custom AI bots with the official Hard baseline!
    let pool_len = entries.len() + 1;
    let key = match preset {
        TeamPreset::Solo => slot,
        TeamPreset::Duo | TeamPreset::Squad | TeamPreset::Custom => usize::from(team),
    };
    let seed_offset = ((seed ^ (seed >> 17)) as usize) % pool_len;
    let idx = (key + seed_offset) % pool_len;
    entries.get(idx)
}
