use super::{
    board::{Board, CELLS, CellKind, MAX_SLOTS, RADIUS, TILE, cell, center, index},
    combat::{INTERACT_RADIUS, Level, MatchMode, MatchStats, PlayMode, REGEN_DELAY, max_hp},
    fog::{self, COS_HALF_FOV, HALF_FOV},
};
use crate::{
    ammo::AmmoCaliber,
    armor::{ArmorLevel, ArmorState},
    grenade::{COMBAT_SLOTS, GrenadeKind, SlotEntry},
    gun_settings::{Field, GunSettings},
    sound_print::{SoundEvent, SoundKind},
    weapon::WeaponKind,
    weapon_settings::{MeleeField, MeleeProfile, Module},
};
use crate::sim_math::*;

const DIRS: [IVec2; 4] = [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y];
const ALL_DIRS: [IVec2; 8] = [
    IVec2::X,
    IVec2::Y,
    IVec2::NEG_X,
    IVec2::NEG_Y,
    ivec2(1, 1),
    ivec2(-1, 1),
    ivec2(1, -1),
    ivec2(-1, -1),
];
const SWEEP_RAYS: usize = 17;
const SWEEP_INTERVAL: f32 = 0.16;
const BELIEF_TTL: f32 = 8.0;
const SOUND_TTL: f32 = 5.0;
const HURT_ALERT_TTL: f32 = 2.6;
const CRATE_MEMORY_TTL: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WeaponClass {
    Rifle,
    Smg,
    Pistol,
    Sniper,
    Shotgun,
    Spear,
    Dagger,
}

impl WeaponClass {
    pub fn from_weapon(kind: WeaponKind) -> Self {
        match kind {
            WeaponKind::Shotgun => Self::Shotgun,
            WeaponKind::Spear => Self::Spear,
            WeaponKind::Dagger | WeaponKind::Saber => Self::Dagger,
            WeaponKind::Rifle | WeaponKind::Crossbow => Self::Sniper,
            WeaponKind::Pistol => Self::Pistol,
            WeaponKind::Carbine => Self::Rifle,
            _ => match kind.asset_index().map(|i| crate::weapon::FIREARMS[i].group) {
                Some("snipers") => Self::Sniper,
                Some("shotguns") => Self::Shotgun,
                Some("smgs") => Self::Smg,
                Some("pistols") => Self::Pistol,
                _ => Self::Rifle,
            },
        }
    }

    pub const fn idx(self) -> usize {
        self as usize
    }

    pub fn is_melee(self) -> bool {
        matches!(self, Self::Spear | Self::Dagger)
    }
}

/// Evaluates intrinsic combat strength of a weapon on a given arena wall density (`0..=100`).
pub(crate) fn weapon_base_rating(kind: WeaponKind, wall_density: usize) -> f32 {
    match kind {
        WeaponKind::Carbine => 8.9,
        WeaponKind::Shotgun => {
            if wall_density >= 24 {
                8.8
            } else {
                7.5
            }
        }
        WeaponKind::Rifle => {
            if wall_density <= 18 {
                8.9
            } else {
                7.2
            }
        }
        WeaponKind::Spear => 4.2,
        WeaponKind::Crossbow => 7.4,
        WeaponKind::Dagger | WeaponKind::Saber => 1.0,
        WeaponKind::Groza | WeaponKind::Mk14 => 9.6,
        WeaponKind::Frost => 9.5,
        WeaponKind::Pistol => 5.6,
        _ => match WeaponClass::from_weapon(kind) {
            WeaponClass::Shotgun => {
                if wall_density >= 24 {
                    8.8
                } else {
                    7.5
                }
            }
            WeaponClass::Sniper => {
                if wall_density <= 18 {
                    8.9
                } else {
                    7.2
                }
            }
            WeaponClass::Smg => {
                if wall_density >= 20 {
                    8.7
                } else {
                    8.1
                }
            }
            WeaponClass::Pistol => 5.6,
            _ => 8.6,
        },
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GrenadeThrow {
    pub kind: GrenadeKind,
    pub target: Vec2,
    /// Optional pre-cooked fuse in seconds (clamped to `[0.35, kind.cook_duration()]` for Frag/Smoke; ignored for Incendiary).
    pub fuse: Option<f32>,
}

pub(crate) const TEAM_PACKET_BYTES: usize = 32;
pub(crate) const TEAM_MSG_COOLDOWN: f32 = 0.25;
pub(crate) const TEAM_MSG_MAX_INBOX: usize = 32;
pub(crate) const TEAM_MSG_HUD_TTL: f32 = 3.5;

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotDropAction {
    Slot(usize),
    Armor,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeamSignal {
    EnemySpotted,
    NeedBackup,
    PushZone,
    Regroup,
    AssignFlank,
    AssignSuppress,
    AssignLoot,
    FocusTarget,
    LootDrop,
    AckOrder,
    DeclineOrder,
    Custom(u8),
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TeamPacket {
    pub signal: TeamSignal,
    pub pos: Option<Vec2>,
    pub target_id: Option<usize>,
    pub assignee: Option<usize>,
    pub payload: [u8; TEAM_PACKET_BYTES],
    pub payload_len: u8,
}

#[allow(dead_code)]
impl TeamPacket {
    pub const fn quick(signal: TeamSignal, pos: Option<Vec2>, target_id: Option<usize>) -> Self {
        Self {
            signal,
            pos,
            target_id,
            assignee: None,
            payload: [0; TEAM_PACKET_BYTES],
            payload_len: 0,
        }
    }

    pub const fn order(
        signal: TeamSignal,
        assignee: Option<usize>,
        pos: Option<Vec2>,
        target_id: Option<usize>,
    ) -> Self {
        Self {
            signal,
            pos,
            target_id,
            assignee,
            payload: [0; TEAM_PACKET_BYTES],
            payload_len: 0,
        }
    }

    pub fn custom(channel: u8, bytes: &[u8]) -> Self {
        let len = bytes.len().min(TEAM_PACKET_BYTES);
        let mut payload = [0u8; TEAM_PACKET_BYTES];
        payload[..len].copy_from_slice(&bytes[..len]);
        Self {
            signal: TeamSignal::Custom(channel),
            pos: None,
            target_id: None,
            assignee: None,
            payload,
            payload_len: len as u8,
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct TeamMessage {
    pub sender: usize,
    pub team: u8,
    pub time: f32,
    pub packet: TeamPacket,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct VisibleTeammate {
    pub id: usize,
    pub pos: Vec2,
    pub hp: f32,
    pub armor: ArmorLevel,
    pub weapon: WeaponKind,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct ControlZoneInfo {
    pub id: u32,
    pub pos: Vec2,
    pub radius: f32,
    pub remaining: f32,
    pub max_duration: f32,
    pub owner: Option<u8>,
    pub contested: bool,
    pub team_counts: [u8; 2],
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct TeamState {
    pub play_mode: PlayMode,
    pub my_team: u8,
    pub team_size: u8,
    pub my_team_score: f32,
    pub enemy_top_score: f32,
    pub target_score: f32,
    pub my_gold: u32,
    pub locked_weapons: u64,
}

impl Default for TeamState {
    fn default() -> Self {
        Self {
            play_mode: PlayMode::Legacy,
            my_team: 0,
            team_size: 1,
            my_team_score: 0.0,
            enemy_top_score: 0.0,
            target_score: 0.0,
            my_gold: 0,
            locked_weapons: 0,
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct ShopSnapshot {
    pub gold: u32,
    pub owned_weapon: WeaponKind,
    pub pending_armor: ArmorLevel,
    pub pending_throwable: Option<GrenadeKind>,
    pub pending_ammo_packs: u8,
    pub my_team_score: f32,
    pub enemy_top_score: f32,
    pub target_score: f32,
}

#[derive(Default, Clone, Copy)]
pub struct BotInput {
    pub movement: Vec2,
    pub aim: Vec2,
    pub held: bool,
    pub pressed: bool,
    pub ads: bool,
    pub reload: bool,
    pub run: bool,
    pub jump: bool,
    pub dive: bool,
    pub melee_throw: bool,
    pub melee_brace: bool,
    pub interact: bool,
    pub switch_slot: Option<usize>,
    pub pickup_replace_slot: Option<usize>,
    pub throw_grenade: Option<GrenadeThrow>,
    pub drop_item: Option<BotDropAction>,
    pub team_message: Option<TeamPacket>,
}

#[allow(dead_code)]
#[derive(Clone, Copy)]
pub(crate) struct GrenadeThreat {
    pub pos: Vec2,
    pub velocity: Vec2,
    pub kind: GrenadeKind,
    pub fuse: f32,
    pub radius: f32,
}

#[allow(dead_code)]
#[derive(Clone, Copy)]
pub(crate) struct FireHazard {
    pub pos: Vec2,
    pub radius: f32,
    pub remaining: f32,
}

#[allow(dead_code)]
#[derive(Clone, Copy)]
pub(crate) struct VisibleEnemy {
    pub id: usize,
    pub pos: Vec2,
    pub velocity: Vec2,
    pub facing: Vec2,
    pub hp: f32,
    pub armor: ArmorLevel,
    pub lift: f32,
    pub weapon: WeaponKind,
    pub invuln: bool,
    pub reloading: bool,
    pub burning: bool,
    pub aiming: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct IncomingShot {
    pub pos: Vec2,
    pub dir: Vec2,
    pub speed: f32,
    pub height: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct CrateInfo {
    pub pos: Vec2,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MatchStanding {
    pub mode: MatchMode,
    pub rank: usize,
    pub total_fighters: usize,
    pub alive_fighters: usize,
    pub kills: u16,
    pub deaths: u16,
    pub damage_dealt: u32,
    pub leader_kills: u16,
    pub total_kills: u16,
    pub target_kills: u16,
}

#[allow(dead_code)]
#[derive(Clone, Copy)]
pub(crate) struct DropInfo {
    pub pos: Vec2,
    pub weapon: Option<WeaponKind>,
    pub throwable: Option<(GrenadeKind, u8)>,
    pub armor: Option<ArmorState>,
    pub ammo: Option<(AmmoCaliber, u16)>,
    pub ttl: f32,
}

#[allow(dead_code)]
pub(crate) struct BotView<'a> {
    pub board: &'a Board,
    pub board_version: u32,
    pub id: usize,
    pub level: Level,
    pub weapon_kind: WeaponKind,
    pub weapon_class: WeaponClass,
    pub loadout_slots: [Option<SlotEntry>; COMBAT_SLOTS],
    pub active_slot: usize,
    pub throwable: Option<(GrenadeKind, u8)>,
    pub grenade_cooldown: f32,
    pub switch_cooldown: f32,
    pub armor: ArmorState,
    pub settings: Option<GunSettings>,
    pub melee_profile: Option<MeleeProfile>,
    pub range: f32,
    pub aim_look: f32,
    pub ammo: Option<(u8, u8)>,
    pub reloading: bool,
    pub cycling: bool,
    pub aim_ready: bool,
    pub throw_ready: bool,
    pub throw_charge: f32,
    pub burning: bool,
    pub pos: Vec2,
    pub facing: Vec2,
    pub lift: f32,
    pub hp: f32,
    pub last_hurt: f32,
    pub last_hurt_dir: Option<Vec2>,
    pub next_trigger: f32,
    pub jump_cooldown: f32,
    pub invuln_timer: f32,
    pub time: f32,
    pub dt: f32,
    pub last_damage: f32,
    pub overwatch_hold: bool,
    pub standing: MatchStanding,
    pub team_state: TeamState,
    pub screen_rect: Rect,
    pub is_deathmatch: bool,
    pub is_loot_mode: bool,
    pub active_smokes: &'a [fog::SmokeOccluder],
    pub grenade_threats: &'a [GrenadeThreat],
    pub fire_hazards: &'a [FireHazard],
    pub visible_enemies: &'a [VisibleEnemy],
    pub teammates: &'a [VisibleTeammate],
    pub zones: &'a [ControlZoneInfo],
    pub team_messages: &'a [TeamMessage],
    pub incoming_shots: &'a [IncomingShot],
    pub visible_crates: &'a [CrateInfo],
    pub visible_drops: &'a [DropInfo],
}

#[derive(Clone, Copy)]
pub(crate) struct Skill {
    pub reaction: f32,
    pub cadence: f32,
    pub error: f32,
    pub turn: f32,
    pub lead: f32,
    pub hearing_mult: f32,
    pub hearing_noise: f32,
}

pub(crate) fn move_speeds(level: Level) -> (f32, f32) {
    let bal = crate::balance::combat_balance();
    let walk_scale = bal.walk_speed / 74.0;
    let run_scale = bal.run_speed / 128.0;
    let (w, r) = match level {
        Level::Easy => (48.0, 74.0),
        Level::Medium => (62.0, 100.0),
        Level::Hard => (74.0, 124.0),
    };
    (w * walk_scale, r * run_scale)
}

pub(crate) fn skill_profile(level: Level) -> Skill {
    match level {
        Level::Easy => Skill {
            reaction: 0.56,
            cadence: 0.52,
            error: 0.16,
            turn: 3.1,
            lead: 0.0,
            hearing_mult: 0.55,
            hearing_noise: 34.0,
        },
        Level::Medium => Skill {
            reaction: 0.23,
            cadence: 0.20,
            error: 0.036,
            turn: 6.4,
            lead: 0.65,
            hearing_mult: 0.82,
            hearing_noise: 16.0,
        },
        Level::Hard => Skill {
            reaction: 0.04,
            cadence: 0.0,
            error: 0.002,
            turn: 15.0,
            lead: 1.0,
            hearing_mult: 1.0,
            hearing_noise: 6.0,
        },
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tactic {
    Explore,
    Investigate,
    Engage,
    Peek,
    Retreat,
    Hunt,
    Loot,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PeekPhase {
    Cover,
    SwingOut,
    SnapBack,
}

#[derive(Clone, Copy)]
struct PeekState {
    cover_tile: IVec2,
    peek_tile: IVec2,
    phase: PeekPhase,
    timer: f32,
    shots_fired: u8,
    prev_trigger: f32,
    session_started: f32,
    target_id: usize,
}

#[derive(Clone, Copy)]
struct EnemyBelief {
    active: bool,
    last_pos: Vec2,
    last_vel: Vec2,
    predicted_pos: Vec2,
    last_seen: f32,
    last_heard: f32,
    last_sound_kind: Option<SoundKind>,
    reloading_until: f32,
    last_hp: f32,
    weapon: WeaponKind,
    visible_now: bool,
}

impl Default for EnemyBelief {
    fn default() -> Self {
        Self {
            active: false,
            last_pos: Vec2::ZERO,
            last_vel: Vec2::ZERO,
            predicted_pos: Vec2::ZERO,
            last_seen: -100.0,
            last_heard: -100.0,
            last_sound_kind: None,
            reloading_until: -100.0,
            last_hp: max_hp(),
            weapon: WeaponKind::Carbine,
            visible_now: false,
        }
    }
}

/// Persistent per-opponent behavior model learned over an entire match (across respawns).
#[derive(Clone, Copy, Default)]
pub(crate) struct OpponentProfile {
    pub samples: u32,
    pub avg_dist: f32,
    pub rush_score: f32,
    pub jump_rate: f32,
    pub strafe_bias: f32,
    pub class_counts: [u16; 7],
    pub kills_on_me: u16,
    pub my_kills_on: u16,
}

impl OpponentProfile {
    fn dominant_class(&self) -> Option<WeaponClass> {
        let classes = [
            WeaponClass::Rifle,
            WeaponClass::Smg,
            WeaponClass::Pistol,
            WeaponClass::Sniper,
            WeaponClass::Shotgun,
            WeaponClass::Spear,
            WeaponClass::Dagger,
        ];
        self.class_counts
            .iter()
            .enumerate()
            .filter(|&(_, &c)| c > 0)
            .max_by_key(|&(_, &c)| c)
            .map(|(i, _)| classes[i])
    }

    fn record_visual(&mut self, self_pos: Vec2, enemy: &VisibleEnemy) {
        self.samples += 1;
        let alpha = if self.samples < 12 { 0.25 } else { 0.04 };
        let to_enemy = enemy.pos - self_pos;
        let dist = to_enemy.length();
        let dir = to_enemy.normalize_or_zero();
        let closing = -(enemy.velocity.dot(dir));
        let side = vec2(-dir.y, dir.x);
        let lat_sign = enemy.velocity.dot(side).signum();
        let jumping = if enemy.lift > 1.0 { 1.0 } else { 0.0 };

        if self.samples == 1 {
            self.avg_dist = dist;
            self.rush_score = closing;
            self.jump_rate = jumping;
            self.strafe_bias = lat_sign;
        } else {
            self.avg_dist += (dist - self.avg_dist) * alpha;
            self.rush_score += (closing - self.rush_score) * alpha;
            self.jump_rate += (jumping - self.jump_rate) * alpha;
            self.strafe_bias += (lat_sign - self.strafe_bias) * 0.05;
        }
        let cidx = WeaponClass::from_weapon(enemy.weapon).idx();
        self.class_counts[cidx] = self.class_counts[cidx].saturating_add(1);
    }

    fn record_sound(&mut self, kind: SoundKind) {
        match kind {
            SoundKind::RunStep => {
                self.rush_score = (self.rush_score + 6.0).clamp(-80.0, 120.0);
            }
            SoundKind::WalkStep => {
                self.rush_score = (self.rush_score - 3.0).clamp(-80.0, 120.0);
            }
            SoundKind::JumpLand => {
                self.jump_rate = (self.jump_rate + 0.06).clamp(0.0, 1.0);
            }
            _ => {}
        }
    }
}

pub(crate) struct BotBrain {
    id: usize,
    explored_at: Vec<f32>,
    last_sweep: f32,
    last_sweep_pos: Vec2,
    last_sweep_facing: Vec2,
    last_sweep_jump: bool,
    last_sweep_rect: Rect,
    sweep_board_ver: u32,
    beliefs: [EnemyBelief; MAX_SLOTS],
    profiles: [OpponentProfile; MAX_SLOTS],
    last_crate_heard: Option<(Vec2, f32)>,
    dist_from_self: Vec<u16>,
    cached_self_cell: IVec2,
    cached_self_ver: u32,
    dist_to_goal: Vec<u16>,
    cached_goal_cell: IVec2,
    cached_goal_ver: u32,
    hit_alert_dir: Option<Vec2>,
    hit_alert_time: f32,
    tactic: Tactic,
    peek_state: Option<PeekState>,
    peek_cooldown_until: f32,
    retreat_started: f32,
    retreat_cooldown_until: f32,
    retreat_tile: Option<IVec2>,
    target: Option<usize>,
    contact: f32,
    waypoint: Option<Vec2>,
    explore_goal: Option<IVec2>,
    explore_set_at: f32,
    observed_pos: Vec2,
    observed_vel: Vec2,
    observe_in: f32,
    strafe_dir: f32,
    strafe_timer: f32,
    rear_check_timer: f32,
    peek_timer: f32,
    scout_timer: f32,
    scout_cooldown: f32,
    ally_callout: Option<(TeamSignal, Vec2, f32)>,
    pending_order_reply: Option<(TeamSignal, Option<Vec2>, f32)>,
    last_radio_sent: f32,
}

impl BotBrain {
    pub fn new(id: usize, spawn: Vec2) -> Self {
        let invalid = ivec2(-1, -1);
        let mut brain = Self {
            id,
            explored_at: vec![-100.0; CELLS],
            last_sweep: -10.0,
            last_sweep_pos: spawn,
            last_sweep_facing: Vec2::ZERO,
            last_sweep_jump: false,
            last_sweep_rect: Rect::new(0., 0., 0., 0.),
            sweep_board_ver: u32::MAX,
            beliefs: [EnemyBelief::default(); MAX_SLOTS],
            profiles: [OpponentProfile::default(); MAX_SLOTS],
            last_crate_heard: None,
            dist_from_self: vec![u16::MAX; CELLS],
            cached_self_cell: invalid,
            cached_self_ver: u32::MAX,
            dist_to_goal: vec![u16::MAX; CELLS],
            cached_goal_cell: invalid,
            cached_goal_ver: u32::MAX,
            hit_alert_dir: None,
            hit_alert_time: -100.0,
            tactic: Tactic::Explore,
            peek_state: None,
            peek_cooldown_until: -100.0,
            retreat_started: -100.0,
            retreat_cooldown_until: -100.0,
            retreat_tile: None,
            target: None,
            contact: 0.0,
            waypoint: None,
            explore_goal: None,
            explore_set_at: -100.0,
            observed_pos: spawn,
            observed_vel: Vec2::ZERO,
            observe_in: 0.0,
            strafe_dir: if id.is_multiple_of(2) { 1.0 } else { -1.0 },
            strafe_timer: 0.4 + (id as f32) * 0.13,
            rear_check_timer: 1.8 + (id as f32) * 0.25,
            peek_timer: 0.0,
            scout_timer: 0.0,
            scout_cooldown: 0.4 + (id as f32) * 0.15,
            ally_callout: None,
            pending_order_reply: None,
            last_radio_sent: -10.0,
        };
        let tile = cell(spawn);
        if crate::editor::board::in_bounds(tile) {
            brain.explored_at[index(tile)] = 0.0;
        }
        brain
    }

    /// Resets transient spatial/combat state upon respawn while retaining learned `profiles`.
    pub fn on_respawn(&mut self, spawn: Vec2) {
        self.tactic = Tactic::Explore;
        self.peek_state = None;
        self.peek_cooldown_until = -100.0;
        self.retreat_tile = None;
        self.target = None;
        self.contact = 0.0;
        self.waypoint = None;
        self.explore_goal = None;
        self.hit_alert_dir = None;
        self.hit_alert_time = -100.0;
        self.observed_pos = spawn;
        self.observed_vel = Vec2::ZERO;
        self.observe_in = 0.0;
        self.cached_self_cell = ivec2(-1, -1);
        self.cached_goal_cell = ivec2(-1, -1);
        self.beliefs = [EnemyBelief::default(); MAX_SLOTS];
        self.last_sweep = -10.0;
        self.scout_timer = 0.0;
        self.scout_cooldown = 0.2;
        self.ally_callout = None;
        self.pending_order_reply = None;
        self.explored_at.fill(-100.0);
        let tile = cell(spawn);
        if crate::editor::board::in_bounds(tile) {
            self.explored_at[index(tile)] = 0.0;
        }
    }

    #[allow(dead_code)]
    pub fn navigation(&self) -> (Option<usize>, Option<Vec2>, f32) {
        (self.target, self.waypoint, self.contact)
    }

    #[allow(dead_code)]
    pub fn is_retreating(&self) -> bool {
        self.tactic == Tactic::Retreat
    }

    #[allow(dead_code)]
    pub fn is_peeking(&self) -> bool {
        self.tactic == Tactic::Peek
    }

    #[allow(dead_code)]
    pub fn is_looting(&self) -> bool {
        self.tactic == Tactic::Loot
    }

    #[allow(dead_code)]
    pub fn known_enemy_position(&self) -> Option<Vec2> {
        self.beliefs
            .iter()
            .filter(|b| b.active)
            .max_by(|a, b| a.last_seen.max(a.last_heard).total_cmp(&b.last_seen.max(b.last_heard)))
            .map(|b| b.predicted_pos)
    }

    #[allow(dead_code)]
    pub fn opponent_profile(&self, slot: usize) -> (u32, f32, f32) {
        let p = self.profiles[slot];
        (p.samples, p.rush_score, p.jump_rate)
    }

    pub fn on_hit(&mut self, from_dir: Vec2, time: f32) {
        if let Some(dir) = from_dir.try_normalize() {
            self.hit_alert_dir = Some(dir);
            self.hit_alert_time = time;
        }
    }

    pub fn on_team_message(&mut self, msg: TeamMessage) {
        if let Some(target_slot) = msg.packet.assignee
            && target_slot != self.id
        {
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
        if let Some(pos) = msg.packet.pos {
            let urgent_signal = matches!(
                msg.packet.signal,
                TeamSignal::AssignFlank
                    | TeamSignal::AssignSuppress
                    | TeamSignal::AssignLoot
                    | TeamSignal::NeedBackup
                    | TeamSignal::LootDrop
                    | TeamSignal::EnemySpotted
                    | TeamSignal::FocusTarget
            );
            let replace = self.ally_callout.is_none_or(|(_, _, prev_t)| {
                msg.time >= prev_t || (urgent_signal && msg.time + 0.5 >= prev_t)
            });
            if replace {
                self.ally_callout = Some((msg.packet.signal, pos, msg.time));
            }
            if matches!(
                msg.packet.signal,
                TeamSignal::EnemySpotted | TeamSignal::FocusTarget | TeamSignal::AssignFlank | TeamSignal::AssignSuppress
            ) && let Some(tid) = msg.packet.target_id
                && tid < MAX_SLOTS
                && msg.time >= self.beliefs[tid].last_heard
            {
                let b = &mut self.beliefs[tid];
                b.active = true;
                b.last_pos = pos;
                b.predicted_pos = pos;
                b.last_heard = msg.time;
            }
        }
    }

    pub fn on_kill_event(
        &mut self,
        self_id: usize,
        killer: usize,
        victim: usize,
        killer_weapon: WeaponKind,
    ) {
        if killer < MAX_SLOTS && killer != self_id {
            let p = &mut self.profiles[killer];
            let c = WeaponClass::from_weapon(killer_weapon).idx();
            p.class_counts[c] = p.class_counts[c].saturating_add(2);
            if victim == self_id {
                p.kills_on_me = p.kills_on_me.saturating_add(1);
            }
        }
        if killer == self_id && victim < MAX_SLOTS && victim != self_id {
            self.profiles[victim].my_kills_on = self.profiles[victim].my_kills_on.saturating_add(1);
        }
        if victim < MAX_SLOTS {
            self.beliefs[victim].active = false;
            self.beliefs[victim].visible_now = false;
        }
    }

    pub fn on_sound(&mut self, level: Level, self_pos: Vec2, event: SoundEvent, time: f32) {
        let skill = skill_profile(level);
        let max_dist = event.loudness.max(0.0) * skill.hearing_mult;
        let dist = self_pos.distance(event.pos);
        if max_dist <= 0.0 || dist >= max_dist {
            return;
        }
        if event.kind == SoundKind::Crate {
            self.last_crate_heard = Some((event.pos, time));
            return;
        }
        let Some(source_id) = event.source else {
            return;
        };
        if source_id >= MAX_SLOTS {
            return;
        }
        if level == Level::Hard {
            self.profiles[source_id].record_sound(event.kind);
        }
        let b = &mut self.beliefs[source_id];
        if event.kind == SoundKind::Reload && level != Level::Easy {
            b.reloading_until = time + 1.65;
        }
        if b.visible_now {
            return;
        }
        let loudness = event.kind.loudness();
        let angle = (time * 9.7 + source_id as f32 * 2.1).sin() * std::f32::consts::PI;
        let offset =
            vec2(angle.cos(), angle.sin()) * (skill.hearing_noise * (1.15 - 0.35 * loudness));
        let est = (event.pos + offset).clamp(
            Vec2::splat(TILE * 0.5),
            Vec2::splat(crate::editor::board::SIZE - TILE * 0.5),
        );
        b.active = true;
        b.last_pos = est;
        b.predicted_pos = est;
        b.last_heard = time;
        b.last_sound_kind = Some(event.kind);
    }

    /// Chooses a respawn weapon in `LoadoutDeathmatch` using learned opponent profiles and map geometry.
    pub fn choose_respawn_weapon(
        &self,
        level: Level,
        board: &Board,
        fallback: WeaponKind,
        stats: &[MatchStats; MAX_SLOTS],
    ) -> WeaponKind {
        let available = crate::editor::combat::bot_weapons();
        if available.is_empty() || level == Level::Easy {
            return fallback;
        }
        let density = board.density();
        let pick_matching = |wanted: &[WeaponClass]| -> Option<WeaponKind> {
            wanted.iter().find_map(|&cls| {
                available
                    .iter()
                    .copied()
                    .filter(|&k| WeaponClass::from_weapon(k) == cls)
                    .max_by(|&a, &b| {
                        weapon_base_rating(a, density).total_cmp(&weapon_base_rating(b, density))
                    })
            })
        };
        if level == Level::Medium {
            if density >= 28
                && let Some(shotgun) = pick_matching(&[WeaponClass::Shotgun, WeaponClass::Smg])
            {
                return shotgun;
            }
            return pick_matching(&[WeaponClass::Rifle, WeaponClass::Smg]).unwrap_or(fallback);
        }

        // Hard inspects highest-threat learned rival profile and counters their weapon + behavior.
        let top_threat = self
            .profiles
            .iter()
            .enumerate()
            .filter(|(_, p)| p.samples > 0 || p.kills_on_me > 0 || p.class_counts.iter().any(|&c| c > 0))
            .max_by(|(ia, a), (ib, b)| {
                let score_a = u32::from(a.kills_on_me) * 100
                    + u32::from(stats[*ia].eliminations) * 20
                    + a.samples.min(200);
                let score_b = u32::from(b.kills_on_me) * 100
                    + u32::from(stats[*ib].eliminations) * 20
                    + b.samples.min(200);
                score_a.cmp(&score_b)
            })
            .map(|(_, p)| *p);

        if let Some(p) = top_threat {
            let dominant = p.dominant_class();
            // High jumper or heavy rusher / CQC: kite with versatile high-DPS rifle or SMG.
            if p.jump_rate > 0.22
                || p.rush_score > 16.0
                || matches!(
                    dominant,
                    Some(WeaponClass::Shotgun | WeaponClass::Dagger | WeaponClass::Spear)
                )
            {
                return pick_matching(&[WeaponClass::Rifle, WeaponClass::Smg])
                    .unwrap_or(fallback);
            }
            // Sniper or passive camper: match with Sniper only on very open maps, otherwise fast Rifle/SMG push.
            if dominant == Some(WeaponClass::Sniper) || p.rush_score < -12.0 {
                return if density <= 10 {
                    pick_matching(&[WeaponClass::Sniper, WeaponClass::Rifle])
                } else {
                    pick_matching(&[WeaponClass::Rifle, WeaponClass::Smg, WeaponClass::Shotgun])
                }
                .unwrap_or(fallback);
            }
        }

        pick_matching(&[WeaponClass::Rifle, WeaponClass::Smg]).unwrap_or(fallback)
    }

    fn sweep_vision(&mut self, view: &BotView<'_>) {
        let moved = view.pos.distance_squared(self.last_sweep_pos) > 25.0;
        let turned = view.facing.dot(self.last_sweep_facing) < 0.985;
        let jump_changed = (view.lift > 0.0) != self.last_sweep_jump;
        let rect_moved = (view.screen_rect.x - self.last_sweep_rect.x).abs() > 8.0
            || (view.screen_rect.y - self.last_sweep_rect.y).abs() > 8.0;
        let board_changed = view.board_version != self.sweep_board_ver;
        if view.time - self.last_sweep < SWEEP_INTERVAL
            && !moved
            && !turned
            && !jump_changed
            && !rect_moved
            && !board_changed
        {
            return;
        }
        self.last_sweep = view.time;
        self.last_sweep_pos = view.pos;
        self.last_sweep_facing = view.facing;
        self.last_sweep_jump = view.lift > 0.0;
        self.last_sweep_rect = view.screen_rect;
        self.sweep_board_ver = view.board_version;

        let forward = view.facing.normalize_or_zero();
        let forward = if forward == Vec2::ZERO { Vec2::X } else { forward };
        let right = vec2(-forward.y, forward.x);
        let jumping = view.lift > 0.0;
        for k in 0..SWEEP_RAYS {
            let angle = -HALF_FOV + (2.0 * HALF_FOV) * (k as f32 + 0.5) / SWEEP_RAYS as f32;
            let dir = forward * angle.cos() + right * angle.sin();
            fog::ray_distance_with_smoke(
                view.board,
                view.pos,
                dir,
                jumping,
                view.active_smokes,
                |tile| {
                    // Only tiles currently inside the player-sized 480x270 screen are actually seen!
                    if view.board.in_bounds(tile) && view.screen_rect.contains(center(tile)) {
                        self.explored_at[index(tile)] = view.time;
                    }
                },
            );
        }
    }

    fn update_beliefs(&mut self, view: &BotView<'_>) {
        for b in &mut self.beliefs {
            b.visible_now = false;
        }
        for enemy in view.visible_enemies {
            let b = &mut self.beliefs[enemy.id];
            b.active = true;
            b.last_pos = enemy.pos;
            b.last_vel = enemy.velocity;
            b.predicted_pos = enemy.pos;
            b.last_seen = view.time;
            b.last_hp = enemy.hp;
            b.weapon = enemy.weapon;
            b.visible_now = true;
            if view.level == Level::Hard {
                self.profiles[enemy.id].record_visual(view.pos, enemy);
            }
        }

        let screen_vis = Rect::new(
            view.screen_rect.x - RADIUS,
            view.screen_rect.y - RADIUS,
            view.screen_rect.w + RADIUS * 2.0,
            view.screen_rect.h + RADIUS * 2.0,
        );
        for b in &mut self.beliefs {
            if !b.active || b.visible_now {
                continue;
            }
            let sight_age = view.time - b.last_seen;
            let sound_age = view.time - b.last_heard;
            if sight_age > BELIEF_TTL && sound_age > SOUND_TTL {
                b.active = false;
                continue;
            }
            if view.level != Level::Easy && sight_age < 3.2 && b.last_vel.length_squared() > 16.0 {
                let dt_unseen = sight_age.min(2.6);
                let step = b.last_vel * view.dt;
                let next = view.board.move_body(b.predicted_pos, step);
                if dt_unseen < 2.6 && next.distance_squared(b.predicted_pos) > 0.01 {
                    b.predicted_pos = next;
                }
            }
            // Only dismiss a predicted location if we are actually looking AT it INSIDE our screen (and unsmoked)!
            if screen_vis.contains(b.predicted_pos)
                && fog::can_see_with_smoke(
                    view.board,
                    view.pos,
                    view.facing,
                    view.lift > 0.0,
                    view.active_smokes,
                    b.predicted_pos,
                )
                && sight_age.min(sound_age) > 0.2
            {
                b.active = false;
            }
        }
        if let Some((_, ctime)) = self.last_crate_heard
            && view.time - ctime > CRATE_MEMORY_TTL
        {
            self.last_crate_heard = None;
        } else if let Some((cpos, _)) = self.last_crate_heard
            && view.pos.distance(cpos) <= INTERACT_RADIUS + 6.0
            && view.visible_crates.is_empty()
        {
            // Arrived at heard crate position and it was already looted.
            self.last_crate_heard = None;
        }
    }

    fn ensure_self_distances(&mut self, view: &BotView<'_>) {
        let sc = cell(view.pos);
        if sc != self.cached_self_cell || view.board_version != self.cached_self_ver {
            view.board.distances_into(sc, &mut self.dist_from_self);
            self.cached_self_cell = sc;
            self.cached_self_ver = view.board_version;
        }
    }

    fn ensure_goal_distances(&mut self, view: &BotView<'_>, goal: IVec2) {
        if goal != self.cached_goal_cell || view.board_version != self.cached_goal_ver {
            view.board.distances_into(goal, &mut self.dist_to_goal);
            self.cached_goal_cell = goal;
            self.cached_goal_ver = view.board_version;
        }
    }

    fn next_step_toward(&mut self, view: &BotView<'_>, dest: Vec2) -> (Vec2, bool) {
        let start = cell(view.pos);
        let mut goal = cell(dest);
        if !view.board.in_bounds(goal) || view.board.wall(goal) {
            goal = nearest_floor(view.board, goal).unwrap_or(start);
        }
        if start == goal {
            let delta = dest - view.pos;
            return (delta.normalize_or_zero(), true);
        }
        let c = center(start);
        let dist = view.pos.distance(c);
        if dist > 2.5
            && let Some(w) = self.waypoint
            && cell(w) == start
        {
            return ((w - view.pos).normalize_or_zero(), false);
        }
        self.ensure_goal_distances(view, goal);
        let next_tile = DIRS
            .iter()
            .map(|&d| start + d)
            .filter(|&q| view.board.in_bounds(q) && !view.board.wall(q))
            .min_by_key(|&q| self.dist_to_goal[index(q)]);
        let Some(next) = next_tile else {
            return (Vec2::ZERO, false);
        };
        if self.dist_to_goal[index(next)] == u16::MAX {
            return ((dest - view.pos).normalize_or_zero(), false);
        }
        let target = center(next);
        if dist > 2.0 && (target - c).dot(view.pos - c) <= 0.0 {
            self.waypoint = Some(c);
            return ((c - view.pos).normalize_or_zero(), false);
        }
        self.waypoint = Some(target);
        let dir_tile = next - start;
        let straight = !view.board.wall(next + dir_tile) && dist < 4.5;
        ((target - view.pos).normalize_or_zero(), straight)
    }

    fn pick_explore_tile(&mut self, view: &BotView<'_>) -> IVec2 {
        self.ensure_self_distances(view);
        let self_tile = cell(view.pos);
        let anti_stall = view.time - view.last_damage > 11.0;
        if let Some(goal) = self.explore_goal
            && view.board.in_bounds(goal)
            && !view.board.wall(goal)
            && self.dist_from_self[index(goal)] != u16::MAX
            && self_tile != goal
            && view.time - self.explore_set_at < 6.5
        {
            return goal;
        }
        if anti_stall {
            let hub = self.pick_overwatch_tile(view);
            if self_tile != hub && view.time - self.explored_at[index(hub)] > 9.0 {
                self.explore_goal = Some(hub);
                self.explore_set_at = view.time;
                return hub;
            }
        }
        let center_world = Vec2::splat(view.board.size() * 0.5);
        let side_tiles = view.board.side() as i32;

        let mut best_tile = self_tile;
        let mut best_score = f32::NEG_INFINITY;
        for y in 0..side_tiles {
            for x in 0..side_tiles {
                let tile = ivec2(x, y);
                if view.board.wall(tile) {
                    continue;
                }
                let idx = index(tile);
                let steps = self.dist_from_self[idx];
                if steps == u16::MAX || steps == 0 {
                    continue;
                }
                let raw_staleness = view.time - self.explored_at[idx];
                let staleness = raw_staleness.min(35.0);
                let p = center(tile);
                let dist_center = p.distance(center_world);
                let forward_bias = (p - view.pos).normalize_or_zero().dot(view.facing).max(0.0);
                let open_neighbors = DIRS
                    .iter()
                    .filter(|&&d| !view.board.wall(tile + d))
                    .count();
                let score = if anti_stall {
                    raw_staleness * 10.0 - f32::from(steps) * 0.8
                } else {
                    let mut s = staleness * 4.5 - f32::from(steps) * 0.75 + forward_bias * 2.0;
                    if self.explored_at[idx] < -50.0 {
                        s += 45.0;
                    }
                    if view.level != Level::Easy {
                        s += open_neighbors as f32 * 2.2 - dist_center * 0.02;
                    }
                    s
                };
                if score > best_score {
                    best_score = score;
                    best_tile = tile;
                }
            }
        }
        self.explore_goal = Some(best_tile);
        self.explore_set_at = view.time;
        best_tile
    }

    fn pick_overwatch_tile(&mut self, view: &BotView<'_>) -> IVec2 {
        self.ensure_self_distances(view);
        let self_tile = cell(view.pos);
        let center_world = Vec2::splat(view.board.size() * 0.5);
        let side_tiles = view.board.side() as i32;
        let mut best_tile = self_tile;
        let mut best_score = f32::NEG_INFINITY;
        for y in 0..side_tiles {
            for x in 0..side_tiles {
                let tile = ivec2(x, y);
                if view.board.wall(tile) {
                    continue;
                }
                let steps = self.dist_from_self[index(tile)];
                if steps == u16::MAX {
                    continue;
                }
                let open_neighbors = DIRS
                    .iter()
                    .filter(|&&d| !view.board.wall(tile + d))
                    .count();
                let dist_center = center(tile).distance(center_world);
                let score = -dist_center + open_neighbors as f32 * 10.0;
                if score > best_score {
                    best_score = score;
                    best_tile = tile;
                }
            }
        }
        best_tile
    }

    fn pick_retreat_tile(&mut self, view: &BotView<'_>, threat_pos: Vec2) -> Option<IVec2> {
        self.ensure_self_distances(view);
        let self_tile = cell(view.pos);
        let side_tiles = view.board.side() as i32;
        let mut best: Option<(f32, IVec2)> = None;
        for y in 0..side_tiles {
            for x in 0..side_tiles {
                let tile = ivec2(x, y);
                if tile == self_tile || view.board.wall(tile) {
                    continue;
                }
                let steps = self.dist_from_self[index(tile)];
                if steps == u16::MAX || steps > 10 {
                    continue;
                }
                let p = center(tile);
                if fog::has_line_of_sight(view.board, threat_pos, p, false) {
                    continue;
                }
                let sep = p.distance(threat_pos);
                let cover_bonus = DIRS
                    .iter()
                    .filter(|&&d| view.board.wall(tile + d))
                    .count() as f32
                    * 8.0;
                let score = sep - f32::from(steps) * 14.0 + cover_bonus;
                if best.is_none_or(|(b, _)| score > b) {
                    best = Some((score, tile));
                }
            }
        }
        best.map(|(_, t)| t)
    }

    /// Finds an adjacent (cover_tile, peek_tile) pair within 3 BFS steps for wall-edge peeking.
    fn find_peek_pair(&mut self, view: &BotView<'_>, threat_pos: Vec2) -> Option<(IVec2, IVec2)> {
        self.ensure_self_distances(view);
        let ideal = self.preferred_range(view);
        let side_tiles = view.board.side() as i32;
        let mut best: Option<(f32, IVec2, IVec2)> = None;
        for y in 0..side_tiles {
            for x in 0..side_tiles {
                let cover = ivec2(x, y);
                if view.board.wall(cover) {
                    continue;
                }
                let steps = self.dist_from_self[index(cover)];
                if steps > 3 {
                    continue;
                }
                let cover_pos = center(cover);
                if fog::has_line_of_sight(view.board, cover_pos, threat_pos, false) {
                    continue;
                }
                for dir in DIRS {
                    let peek = cover + dir;
                    if !view.board.in_bounds(peek) || view.board.wall(peek) {
                        continue;
                    }
                    let peek_pos = center(peek);
                    if !fog::has_line_of_sight(view.board, peek_pos, threat_pos, false) {
                        continue;
                    }
                    let d_threat = peek_pos.distance(threat_pos);
                    if d_threat > (ideal + 55.0).min(view.range) || d_threat < 46.0 {
                        continue;
                    }
                    let range_err = (d_threat - ideal).abs();
                    let score = -f32::from(steps) * 18.0 - range_err * 0.25;
                    if best.is_none_or(|(bs, _, _)| score > bs) {
                        best = Some((score, cover, peek));
                    }
                }
            }
        }
        best.map(|(_, c, p)| (c, p))
    }

    fn find_adjacent_cover_step(&mut self, view: &BotView<'_>, threat_pos: Vec2) -> Option<Vec2> {
        self.ensure_self_distances(view);
        let self_tile = cell(view.pos);
        let mut best: Option<(f32, IVec2)> = None;
        for dir in ALL_DIRS {
            let tile = self_tile + dir;
            if !view.board.in_bounds(tile) || view.board.wall(tile) {
                continue;
            }
            let p = center(tile);
            if !fog::has_line_of_sight(view.board, threat_pos, p, false) {
                let score = -view.pos.distance(p) + p.distance(threat_pos) * 0.15;
                if best.is_none_or(|(b, _)| score > b) {
                    best = Some((score, tile));
                }
            }
        }
        best.map(|(_, t)| (center(t) - view.pos).normalize_or_zero())
    }

    fn best_loot_target(&mut self, view: &BotView<'_>) -> Option<Vec2> {
        if !view.is_loot_mode {
            return None;
        }
        self.ensure_self_distances(view);
        let density = view.board.density();
        let current_rating = weapon_base_rating(view.weapon_kind, density);
        let mut best: Option<(f32, Vec2)> = None;

        // Evaluate visible ground weapon or armor drops that strictly upgrade our current gear.
        for drop in view.visible_drops {
            if drop.ttl < 1.8 {
                continue;
            }
            let gain = if let Some(w) = drop.weapon {
                weapon_base_rating(w, density) - current_rating
            } else if let Some(vest) = drop.armor {
                if vest.is_upgrade_over(view.armor) {
                    vest.level.tier() as f32 * 0.9
                } else {
                    0.0
                }
            } else {
                0.0
            };
            if gain <= 0.6 {
                continue;
            }
            let t = cell(drop.pos);
            if !view.board.in_bounds(t) || self.dist_from_self[index(t)] == u16::MAX {
                continue;
            }
            let dist = view.pos.distance(drop.pos);
            let score = gain * 35.0 - dist * 0.35;
            if best.is_none_or(|(bs, _)| score > bs) {
                best = Some((score, drop.pos));
            }
        }

        // Crates roll random firearm from pool (highly desirable when holding Dagger/Spear/Pistol).
        let crate_desire = if view.weapon_class == WeaponClass::Dagger {
            240.0
        } else if matches!(view.weapon_class, WeaponClass::Spear | WeaponClass::Pistol) {
            150.0
        } else {
            0.0
        };
        if crate_desire > 0.0 {
            for cr in view.visible_crates {
                let t = cell(cr.pos);
                if !view.board.in_bounds(t) || self.dist_from_self[index(t)] == u16::MAX {
                    continue;
                }
                let score = crate_desire - view.pos.distance(cr.pos) * 0.4;
                if best.is_none_or(|(bs, _)| score > bs) {
                    best = Some((score, cr.pos));
                }
            }
            if best.is_none()
                && let Some((cpos, _)) = self.last_crate_heard
            {
                let t = cell(cpos);
                if view.board.in_bounds(t) && self.dist_from_self[index(t)] != u16::MAX {
                    let score = crate_desire * 0.7 - view.pos.distance(cpos) * 0.4;
                    if best.is_none_or(|(bs, _)| score > bs) {
                        best = Some((score, cpos));
                    }
                }
            }
        }
        best.map(|(_, p)| p)
    }

    fn should_jump_dodge(&self, view: &BotView<'_>) -> Option<Vec2> {
        if view.level == Level::Easy || view.lift > 0.0 || view.jump_cooldown > 0.0 {
            return None;
        }
        let reaction_window = if view.level == Level::Hard { 0.34 } else { 0.18 };
        let body_center = view.pos - Vec2::Y * 12.0;
        let threat = if view.level == Level::Hard { 14.5 } else { 10.0 };
        for shot in view.incoming_shots {
            if shot.height > super::board::LOW_OBSTACLE_HEIGHT {
                continue;
            }
            let to_self = body_center - (shot.pos - Vec2::Y * shot.height);
            let along = to_self.dot(shot.dir);
            if along < 0.0 || along > shot.speed * reaction_window {
                continue;
            }
            let perp = to_self.perp_dot(shot.dir).abs();
            if perp <= threat {
                let side = vec2(-shot.dir.y, shot.dir.x);
                let sign = if to_self.dot(side) >= 0.0 { 1.0 } else { -1.0 };
                return Some((side * sign).normalize_or_zero());
            }
        }
        None
    }

    fn avoid_hazards(&self, view: &BotView<'_>) -> Option<(Vec2, bool)> {
        if view.level == Level::Easy {
            return None;
        }
        let mut threat_center: Option<Vec2> = None;
        let mut inside_fire_core = false;
        for t in view.grenade_threats {
            if t.fuse <= 1.75 && view.pos.distance(t.pos) < t.radius + 16.0 {
                threat_center = Some(t.pos);
                break;
            }
        }
        if threat_center.is_none() {
            for f in view.fire_hazards {
                let d = view.pos.distance(f.pos);
                if d < f.radius + 10.0 {
                    threat_center = Some(f.pos);
                    inside_fire_core = d < f.radius;
                    break;
                }
            }
        }
        let hazard = threat_center?;
        let mut best_dir = (view.pos - hazard).normalize_or_zero();
        let mut best_score = f32::NEG_INFINITY;
        for d_i in ALL_DIRS {
            let dir = d_i.as_vec2().normalize_or_zero();
            if dir == Vec2::ZERO {
                continue;
            }
            let probe = view.board.move_body(view.pos, dir * 24.0);
            if probe.distance_squared(view.pos) < 36.0 {
                continue;
            }
            let mut score = probe.distance(hazard);
            for f in view.fire_hazards {
                if probe.distance(f.pos) < f.radius + 4.0 {
                    score -= 100.0;
                }
            }
            if score > best_score {
                best_score = score;
                best_dir = dir;
            }
        }
        let jump = view.level == Level::Hard
            && inside_fire_core
            && view.lift <= 0.0
            && view.jump_cooldown <= 0.0;
        Some((best_dir, jump))
    }

    fn keep_los_move(
        &self,
        view: &BotView<'_>,
        enemy_pos: Vec2,
        side: Vec2,
        dir_enemy: Vec2,
        approach: f32,
    ) -> Vec2 {
        let side_unit = (enemy_pos - view.pos).normalize_or_zero().perp() * RADIUS;
        for sign in [self.strafe_dir, -self.strafe_dir] {
            let cand = (dir_enemy * approach + side * sign).normalize_or_zero();
            if cand != Vec2::ZERO {
                let probe = view.board.move_body(view.pos, cand * 12.0);
                if probe.distance_squared(view.pos) > 16.0
                    && !view.board.blocked(probe, RADIUS)
                    && fog::has_line_of_sight(view.board, probe, enemy_pos + side_unit, false)
                    && fog::has_line_of_sight(view.board, probe, enemy_pos - side_unit, false)
                {
                    return cand;
                }
            }
        }
        Vec2::ZERO
    }

    fn low_cover_between(&self, board: &Board, from: Vec2, to: Vec2) -> Option<IVec2> {
        let dist = from.distance(to);
        let dir = (to - from).normalize_or_zero();
        if dist < 8.0 || dir == Vec2::ZERO {
            return None;
        }
        let (_, hit_ground) =
            board.clearance_with_hit(from, dir, dist, crate::weapon::GRIP_HEIGHT);
        let tile = hit_ground?;
        let kind = board.cell_kind(tile);
        if matches!(kind, CellKind::StoneLow | CellKind::WoodLow) {
            let (open_jump, _) =
                board.clearance_with_hit(from, dir, dist, super::board::LOW_OBSTACLE_HEIGHT + 2.0);
            if open_jump + 1.0 >= dist {
                return Some(tile);
            }
        }
        None
    }

    fn destructible_between(&self, board: &Board, from: Vec2, to: Vec2) -> bool {
        let dist = from.distance(to);
        let dir = (to - from).normalize_or_zero();
        if dist < 8.0 || dir == Vec2::ZERO {
            return false;
        }
        let (_, hit) = board.clearance_with_hit(from, dir, dist, crate::weapon::GRIP_HEIGHT);
        hit.is_some_and(|tile| board.cell_kind(tile).destructible())
    }

    fn preferred_range(&self, view: &BotView<'_>) -> f32 {
        match view.weapon_class {
            WeaponClass::Shotgun => 36.0,
            WeaponClass::Pistol => 46.0,
            WeaponClass::Smg => 92.0,
            WeaponClass::Sniper => 170.0,
            WeaponClass::Rifle => {
                view.settings.map_or(112.0, |s| (s[Field::Range] * 0.30).clamp(96.0, 114.0))
            }
            WeaponClass::Spear => {
                if view.throw_ready && view.melee_profile.is_some_and(|p| p.enabled(Module::Throw))
                {
                    118.0
                } else {
                    44.0
                }
            }
            WeaponClass::Dagger => 24.0,
        }
    }

    fn desired_spacing(&self, view: &BotView<'_>, enemy: Option<&VisibleEnemy>) -> (f32, f32) {
        let mut ideal = self.preferred_range(view);
        if view.level == Level::Easy {
            ideal = match view.weapon_class {
                WeaponClass::Shotgun => 68.0,
                WeaponClass::Pistol | WeaponClass::Smg => 90.0,
                WeaponClass::Rifle => 110.0f32.min(view.range * 0.85),
                WeaponClass::Sniper => 122.0f32.min(view.range * 0.85),
                WeaponClass::Spear | WeaponClass::Dagger => ideal,
            };
            return ((ideal - 22.0).max(20.0), (ideal + 18.0).min(128.0));
        }
        if view.level == Level::Hard
            && let Some(e) = enemy
        {
            let ec = WeaponClass::from_weapon(e.weapon);
            let prof = self.profiles[e.id];
            if matches!(
                view.weapon_class,
                WeaponClass::Rifle | WeaponClass::Sniper | WeaponClass::Smg | WeaponClass::Pistol
            ) && (matches!(ec, WeaponClass::Shotgun | WeaponClass::Dagger)
                || prof.rush_score > 20.0)
            {
                ideal = ideal.max(116.0);
            } else if matches!(view.weapon_class, WeaponClass::Shotgun | WeaponClass::Dagger)
                && ec == WeaponClass::Sniper
            {
                ideal = ideal.min(48.0);
            }
        }
        if view.weapon_class == WeaponClass::Sniper {
            return (95.0, 235.0);
        }
        ((ideal - 18.0).max(16.0), (ideal + 18.0).min(130.0))
    }

    fn corner_slice_direction(&self, view: &BotView<'_>, move_dir: Vec2) -> Vec2 {
        let base = move_dir.normalize_or_zero();
        let base = if base == Vec2::ZERO { view.facing } else { base };
        if view.level == Level::Easy {
            return base;
        }
        let mut best_dir = base;
        let mut best_reach = fog::ray_distance(view.board, view.pos, base, false, |_| {});
        for offset in [-0.55f32, 0.55, -0.95, 0.95] {
            let probe = base.rotate(Vec2::from_angle(offset));
            let reach = fog::ray_distance(view.board, view.pos, probe, false, |_| {});
            let unseen_bonus = {
                let sample = cell(view.pos + probe * reach.min(80.0));
                if view.board.in_bounds(sample) && view.time - self.explored_at[index(sample)] > 3.5 {
                    24.0
                } else {
                    0.0
                }
            };
            if reach + unseen_bonus > best_reach + 14.0 {
                best_reach = reach + unseen_bonus;
                best_dir = probe;
            }
        }
        best_dir
    }

    pub fn drive(&mut self, view: &BotView<'_>) -> BotInput {
        for &msg in view.team_messages {
            self.on_team_message(msg);
        }
        let skill = skill_profile(view.level);
        self.sweep_vision(view);
        self.update_beliefs(view);

        self.strafe_timer -= view.dt;
        if self.strafe_timer <= 0.0 {
            self.strafe_dir *= -1.0;
            self.strafe_timer = if view.level == Level::Hard { 0.42 } else { 0.68 };
        }
        self.rear_check_timer -= view.dt;
        self.peek_timer = (self.peek_timer - view.dt).max(0.0);
        self.scout_timer = (self.scout_timer - view.dt).max(0.0);
        self.scout_cooldown = (self.scout_cooldown - view.dt).max(0.0);

        let visible_target = view.visible_enemies.iter().min_by(|a, b| {
            let score = |e: &&VisibleEnemy| {
                let d = view.pos.distance(e.pos);
                (self.target == Some(e.id), !e.invuln, e.hp < 4.0, -d)
            };
            score(b)
                .0
                .cmp(&score(a).0)
                .then_with(|| score(b).1.cmp(&score(a).1))
                .then_with(|| score(b).2.cmp(&score(a).2))
                .then_with(|| view.pos.distance(a.pos).total_cmp(&view.pos.distance(b.pos)))
        });

        let memory = self
            .beliefs
            .iter()
            .enumerate()
            .filter(|(i, b)| *i != view.id && b.active && !b.visible_now)
            .max_by(|a, b| {
                let boost_a = if a.1.reloading_until > view.time { 3.0 } else { 0.0 };
                let boost_b = if b.1.reloading_until > view.time { 3.0 } else { 0.0 };
                (a.1.last_seen.max(a.1.last_heard) + boost_a)
                    .total_cmp(&(b.1.last_seen.max(b.1.last_heard) + boost_b))
            })
            .map(|(i, b)| (i, *b));

        if let Some(e) = visible_target {
            if self.target != Some(e.id) {
                self.contact = 0.0;
                self.observe_in = 0.0;
            }
            self.target = Some(e.id);
            self.contact += view.dt;
        } else {
            self.contact = 0.0;
        }

        let threat_pos_opt = visible_target
            .map(|e| e.pos)
            .or_else(|| memory.map(|(_, b)| b.predicted_pos));
        let losing_trade =
            visible_target.is_some_and(|e| !e.invuln && view.hp <= 5.4 && e.hp > view.hp + 1.4);
        let critical_hp = match view.level {
            Level::Easy => false,
            Level::Medium => {
                let thresh = if view.is_deathmatch { 3.5 } else { 4.8 };
                view.hp <= thresh && visible_target.is_none_or(|e| e.hp > 2.2)
            }
            Level::Hard => {
                let hp_thresh = if view.is_deathmatch { 3.6 } else { 4.8 };
                (view.hp <= hp_thresh || (!view.is_deathmatch && losing_trade))
                    && visible_target.is_none_or(|e| e.hp > 2.6)
                    && !view.weapon_class.is_melee()
            }
        };

        let reload_punish_id = memory
            .filter(|(_, b)| b.reloading_until > view.time && view.level != Level::Easy)
            .map(|(i, _)| i);

        let mut input = BotInput::default();
        // Opportunistic crate / weapon pickup when immediately within reach and strictly an upgrade.
        let loot_goal = self.best_loot_target(view);
        if view.is_loot_mode {
            let density = view.board.density();
            let cur_r = weapon_base_rating(view.weapon_kind, density);
            let near_upgrade_drop = view.visible_drops.iter().any(|d| {
                d.ttl >= 1.2
                    && view.pos.distance(d.pos) <= INTERACT_RADIUS
                    && (d
                        .weapon
                        .is_some_and(|w| weapon_base_rating(w, density) > cur_r + 0.6)
                        || d.armor.is_some_and(|a| a.is_upgrade_over(view.armor)))
            });
            let near_crate = cur_r < 7.0
                && view
                    .visible_crates
                    .iter()
                    .any(|c| view.pos.distance(c.pos) <= INTERACT_RADIUS);
            if near_upgrade_drop || near_crate {
                input.interact = true;
            }
        }

        if self.tactic == Tactic::Retreat {
            let expired = view.time - self.retreat_started > 9.0;
            let healed = view.hp >= 9.0
                || (view.hp >= 7.8 && view.time - view.last_hurt >= REGEN_DELAY + 2.5);
            let cornered_lethal = visible_target.is_some_and(|e| {
                !e.invuln
                    && e.hp <= 2.4
                    && view.pos.distance(e.pos) < view.range
                    && view.next_trigger <= 0.25
            });
            if healed || expired || cornered_lethal || view.time - view.last_damage > 13.0 {
                self.tactic = Tactic::Explore;
                self.retreat_tile = None;
                self.retreat_cooldown_until = view.time + 22.0;
            }
        } else if critical_hp
            && view.time >= self.retreat_cooldown_until
            && view.invuln_timer <= 0.0
            && let Some(threat_pos) = threat_pos_opt
            && let Some(tile) = self.pick_retreat_tile(view, threat_pos)
        {
            self.tactic = Tactic::Retreat;
            self.peek_state = None;
            self.retreat_started = view.time;
            self.retreat_tile = Some(tile);
        }

        // Update or abandon active corner Peek session.
        if let Some(ps) = self.peek_state {
            let threat_dist = threat_pos_opt.map_or(999.0, |p| view.pos.distance(p));
            let abort = self.tactic == Tactic::Retreat
                || threat_pos_opt.is_none()
                || view.weapon_class.is_melee()
                || view.weapon_class == WeaponClass::Shotgun
                || threat_dist < 46.0
                || view.time - ps.session_started > 3.2
                || reload_punish_id.is_some()
                || visible_target.is_some_and(|e| e.invuln || e.hp <= 2.4);
            if abort {
                self.peek_state = None;
                self.peek_cooldown_until = view.time + if view.is_deathmatch { 1.4 } else { 2.2 };
            }
        } else if self.tactic != Tactic::Retreat
            && view.level != Level::Easy
            && !view.weapon_class.is_melee()
            && view.weapon_class != WeaponClass::Shotgun
            && view.time >= self.peek_cooldown_until
            && reload_punish_id.is_none()
            && !view.reloading
            && let Some(threat_pos) = threat_pos_opt
        {
            let threat_id = visible_target
                .map(|e| e.id)
                .or_else(|| memory.map(|(i, _)| i))
                .unwrap_or(0);
            let dist = view.pos.distance(threat_pos);
            let rival_invuln = visible_target.is_some_and(|e| e.invuln);
            let rival_low = visible_target.is_some_and(|e| e.hp <= 2.5);
            let rival_aiming_us = visible_target.is_some_and(|e| {
                (view.pos - e.pos).normalize_or_zero().dot(e.facing) >= 0.85
            });
            let want_peek = !rival_invuln
                && !rival_low
                && match view.level {
                    Level::Easy => false,
                    Level::Medium => {
                        dist > 70.0
                            && view.hp < 8.5
                            && matches!(view.weapon_class, WeaponClass::Sniper | WeaponClass::Rifle)
                    }
                    Level::Hard => {
                        if view.weapon_class == WeaponClass::Sniper {
                            dist > 105.0 && (view.hp < 10.5 || view.next_trigger > 0.05 || rival_aiming_us)
                        } else {
                            dist > 82.0 && view.hp < 8.0
                        }
                    }
                };
            if want_peek && let Some((cover_tile, peek_tile)) = self.find_peek_pair(view, threat_pos) {
                self.peek_state = Some(PeekState {
                    cover_tile,
                    peek_tile,
                    phase: PeekPhase::Cover,
                    timer: 0.0,
                    shots_fired: 0,
                    prev_trigger: view.next_trigger,
                    session_started: view.time,
                    target_id: threat_id,
                });
                self.tactic = Tactic::Peek;
            }
        }

        if self.tactic != Tactic::Retreat {
            if self.peek_state.is_some() {
                self.tactic = Tactic::Peek;
            } else {
                // Prioritize grabbing a weapon upgrade when spawned with Dagger in Loot TDM
                // unless an enemy is dangerously close.
                let urgent_loot = loot_goal.is_some_and(|gp| {
                    view.weapon_class == WeaponClass::Dagger
                        && visible_target.is_none_or(|e| {
                            view.invuln_timer > 0.6 || view.pos.distance(e.pos) > view.pos.distance(gp) * 0.9
                        })
                });
                if urgent_loot {
                    self.tactic = Tactic::Loot;
                } else if visible_target.is_some() {
                    self.tactic = Tactic::Engage;
                    self.target = visible_target.map(|e| e.id);
                } else if loot_goal.is_some() && memory.is_none() {
                    self.tactic = Tactic::Loot;
                } else if let Some((id, b)) = memory {
                    self.target = Some(id);
                    let anti_heal_hunt = view.level == Level::Hard
                        && ((b.last_hp <= 6.8 && view.time - b.last_seen < 6.0)
                            || b.reloading_until > view.time);
                    self.tactic = if anti_heal_hunt {
                        Tactic::Hunt
                    } else {
                        Tactic::Investigate
                    };
                } else if view.time - self.hit_alert_time < HURT_ALERT_TTL {
                    self.tactic = Tactic::Investigate;
                } else {
                    self.tactic = Tactic::Explore;
                    self.target = None;
                }
            }
        }

        let jump_dodge_dir = self.should_jump_dodge(view);

        let mut input = match self.tactic {
            Tactic::Loot => {
                let goal = loot_goal.unwrap_or(view.pos);
                let dist = view.pos.distance(goal);
                if dist <= INTERACT_RADIUS {
                    input.interact = true;
                }
                let (step, _) = self.next_step_toward(view, goal);
                input.movement = if dist > 6.0 { step } else { Vec2::ZERO };
                input.run = dist > 20.0;
                if let Some(dodge) = jump_dodge_dir {
                    input.jump = true;
                    input.movement = dodge;
                }
                let look = if let Some(e) = visible_target {
                    e.pos - view.pos
                } else if dist > 16.0 {
                    self.corner_slice_direction(view, step)
                } else {
                    goal - view.pos
                };
                input.aim = rotate_aim(view.facing, look, skill.turn, view.dt);
                input
            }
            Tactic::Peek => {
                let mut ps = self.peek_state.unwrap();
                let tracked = view
                    .visible_enemies
                    .iter()
                    .find(|e| e.id == ps.target_id)
                    .or(visible_target);
                let threat_pos = tracked
                    .map(|e| e.pos)
                    .or(threat_pos_opt)
                    .unwrap_or_else(|| center(ps.peek_tile));
                let peek_pos = center(ps.peek_tile);
                let cover_pos = center(ps.cover_tile);
                ps.timer += view.dt;

                // Track newly fired shots to count burst/single peeks.
                if view.next_trigger > ps.prev_trigger + 0.04 {
                    ps.shots_fired = ps.shots_fired.saturating_add(1);
                }
                ps.prev_trigger = view.next_trigger;

                if let Some(dodge) = jump_dodge_dir {
                    input.jump = true;
                    input.movement = dodge;
                    input.run = true;
                }

                let max_burst = if matches!(view.weapon_class, WeaponClass::Sniper | WeaponClass::Shotgun) {
                    1
                } else {
                    4
                };

                match ps.phase {
                    PeekPhase::Cover => {
                        let d_cov = view.pos.distance(cover_pos);
                        if d_cov > 4.0 && jump_dodge_dir.is_none() {
                            input.movement = (cover_pos - view.pos).normalize_or_zero();
                            input.run = d_cov > 10.0;
                        }
                        if let Some((ammo, cap)) = view.ammo
                            && ammo * 2 < cap
                        {
                            input.reload = true;
                        }
                        if ps.timer >= 0.24 && !view.reloading && !view.cycling && view.next_trigger <= 0.14 {
                            ps.phase = PeekPhase::SwingOut;
                            ps.timer = 0.0;
                            ps.shots_fired = 0;
                        }
                    }
                    PeekPhase::SwingOut => {
                        let d_peek = view.pos.distance(peek_pos);
                        let have_los = tracked.is_some()
                            && fog::has_line_of_sight(view.board, view.pos, threat_pos, view.lift > 0.0);
                        if !have_los && d_peek > 3.5 && jump_dodge_dir.is_none() {
                            // Step briskly out from cover edge first without ADS slowdown!
                            input.movement = (peek_pos - view.pos).normalize_or_zero();
                            input.run = d_peek > 9.0;
                            input.ads = false;
                        } else if !input.jump {
                            // Counter-strafe to zero velocity and lock ADS as soon as angle clears!
                            input.movement = Vec2::ZERO;
                            input.run = false;
                            input.ads = !view.weapon_class.is_melee();
                        }
                        if let Some(e) = tracked {
                            let prof = self.profiles[e.id];
                            let bias = vec2(-(e.pos - view.pos).y, (e.pos - view.pos).x).normalize_or_zero()
                                * (prof.strafe_bias * 6.0);
                            let target_pt = e.pos + e.velocity * (skill.lead * 0.12) + bias;
                            let desired = (target_pt - view.pos).normalize_or_zero();
                            input.aim = rotate_aim(view.facing, desired, skill.turn, view.dt);
                            let angle_err = input.aim.perp_dot(desired).atan2(input.aim.dot(desired)).abs();
                            let ads_ok = view.lift > 0.0
                                || view.weapon_class != WeaponClass::Sniper
                                || view.aim_ready;
                            if have_los
                                && !e.invuln
                                && ads_ok
                                && angle_err < 0.12
                                && view.next_trigger <= 0.0
                                && ps.shots_fired < max_burst
                            {
                                input.held = true;
                                input.pressed = true;
                            }
                        }
                        let swing_limit = if view.weapon_class == WeaponClass::Sniper {
                            1.05
                        } else {
                            0.68
                        };
                        if ps.shots_fired >= max_burst || ps.timer >= swing_limit {
                            ps.phase = PeekPhase::SnapBack;
                            ps.timer = 0.0;
                        }
                    }
                    PeekPhase::SnapBack => {
                        let d_cov = view.pos.distance(cover_pos);
                        if d_cov > 4.0 && jump_dodge_dir.is_none() {
                            input.movement = (cover_pos - view.pos).normalize_or_zero();
                            input.run = true;
                        }
                        if ps.timer >= 0.36 || d_cov <= 4.5 {
                            ps.phase = PeekPhase::Cover;
                            ps.timer = 0.0;
                            ps.shots_fired = 0;
                        }
                    }
                }
                if input.aim == Vec2::ZERO {
                    input.aim = rotate_aim(view.facing, threat_pos - view.pos, skill.turn, view.dt);
                }
                self.peek_state = Some(ps);
                input
            }
            Tactic::Retreat => {
                let tile = self.retreat_tile.unwrap_or_else(|| cell(view.pos));
                let goal_world = center(tile);
                let dist_goal = view.pos.distance(goal_world);
                let (move_dir, _) = if dist_goal > 6.0 {
                    self.next_step_toward(view, goal_world)
                } else {
                    (Vec2::ZERO, false)
                };
                input.movement = move_dir;
                input.run = dist_goal > 10.0;
                if let Some(dir) = jump_dodge_dir {
                    input.jump = true;
                    input.movement = dir;
                    input.run = true;
                }
                let aim_target = if let Some(e) = visible_target {
                    e.pos
                } else if dist_goal <= 14.0
                    && let Some(tp) = threat_pos_opt
                {
                    tp
                } else if move_dir.length_squared() > 0.01 {
                    view.pos + move_dir * 40.0
                } else {
                    view.pos + view.facing * 40.0
                };
                input.aim = rotate_aim(view.facing, aim_target - view.pos, skill.turn, view.dt);
                if let Some((ammo, cap)) = view.ammo
                    && ammo < cap
                {
                    input.reload = true;
                }
                if let Some(e) = visible_target
                    && !e.invuln
                {
                    let aligned = view
                        .facing
                        .perp_dot((e.pos - view.pos).normalize_or_zero())
                        .abs()
                        < 0.2;
                    if aligned && view.pos.distance(e.pos) <= view.range && view.next_trigger <= 0.0 {
                        input.held = true;
                        input.pressed = true;
                    }
                }
                input
            }
            Tactic::Engage => {
                let e = visible_target.unwrap();
                let to_enemy = e.pos - view.pos;
                let dist = to_enemy.length();
                let dir_enemy = to_enemy.normalize_or_zero();
                let side = vec2(-dir_enemy.y, dir_enemy.x);
                let clear_los = fog::has_line_of_sight(view.board, view.pos, e.pos, false);
                let low_cover_tile = (!clear_los)
                    .then(|| self.low_cover_between(view.board, view.pos, e.pos))
                    .flatten();
                let wood_cover = !clear_los && self.destructible_between(view.board, view.pos, e.pos);

                let enemy_profile = self.profiles[e.id];
                let frequent_jumper =
                    view.level == Level::Hard && enemy_profile.jump_rate > 0.20;

                if let Some(dodge) = jump_dodge_dir {
                    input.jump = true;
                    input.movement = dodge;
                    input.run = true;
                } else if (low_cover_tile.is_some() || (frequent_jumper && e.lift > 6.0 && clear_los))
                    && view.lift <= 0.0
                    && view.jump_cooldown <= 0.0
                    && dist <= view.range
                    && (view.level != Level::Easy || (view.time * 1.3 + view.id as f32).sin() > 0.35)
                    && view.next_trigger <= 0.14
                    && !view.reloading
                    && !view.cycling
                {
                    input.jump = true;
                }

                let jumping_clear =
                    view.lift > super::board::LOW_OBSTACLE_HEIGHT - crate::weapon::GRIP_HEIGHT + 0.2;
                let (min_range, max_range) = self.desired_spacing(view, Some(e));

                let low_ammo = view.ammo.is_some_and(|(a, _)| a == 0);
                let shotgun_close_duel = view.weapon_class == WeaponClass::Shotgun
                    && (WeaponClass::from_weapon(e.weapon) == WeaponClass::Shotgun || dist > 52.0);
                let recovering = low_ammo
                    || (view.reloading && view.ammo.is_some_and(|(a, _)| a <= 1))
                    || (view.cycling
                        && ((view.weapon_class == WeaponClass::Shotgun && !shotgun_close_duel)
                            || view.weapon_class == WeaponClass::Sniper && e.hp > 6.5));
                let duck_dir = if view.level == Level::Hard && (recovering || (e.invuln && dist < 130.0)) {
                    self.find_adjacent_cover_step(view, e.pos)
                } else {
                    None
                };

                if input.jump && jump_dodge_dir.is_some() {
                } else if let Some(duck) = duck_dir {
                    input.movement = duck;
                    input.run = true;
                } else if view.level == Level::Hard
                    && view.lift <= 0.0
                    && view.jump_cooldown <= 0.0
                    && view.cycling
                    && clear_los
                    && !e.invuln
                    && matches!(view.weapon_class, WeaponClass::Sniper | WeaponClass::Shotgun)
                    && matches!(
                        WeaponClass::from_weapon(e.weapon),
                        WeaponClass::Sniper | WeaponClass::Shotgun
                    )
                {
                    input.jump = true;
                    input.movement = side * self.strafe_dir;
                    input.run = true;
                } else if e.invuln && view.level == Level::Hard {
                    // Respect enemy spawn shield: hold outside lethal range & pre-aim rather than suiciding into immunity.
                    if dist < min_range.max(105.0) {
                        input.movement = (-dir_enemy + side * self.strafe_dir * 0.4).normalize_or_zero();
                        input.run = true;
                    } else {
                        input.movement = side * self.strafe_dir * 0.6;
                    }
                } else if !clear_los && low_cover_tile.is_none() && !wood_cover {
                    let (step, straight) = self.next_step_toward(view, e.pos);
                    input.movement = step;
                    input.run = view.level != Level::Easy && straight;
                } else if view.weapon_class == WeaponClass::Dagger {
                    let clear_wide =
                        fog::has_line_of_sight(view.board, view.pos, e.pos + side * RADIUS, false)
                            && fog::has_line_of_sight(view.board, view.pos, e.pos - side * RADIUS, false);
                    let in_enemy_fov =
                        (view.pos - e.pos).normalize_or_zero().dot(e.facing) >= COS_HALF_FOV - 0.05;
                    if dist > 24.0 || !clear_wide {
                        let step = if clear_wide {
                            let flank_off = if view.level == Level::Hard && in_enemy_fov {
                                side * self.strafe_dir * 0.65
                            } else if view.level == Level::Medium {
                                side * self.strafe_dir * 0.28
                            } else {
                                Vec2::ZERO
                            };
                            let move_vec = (dir_enemy + flank_off).normalize_or_zero();
                            if !view.board.blocked(view.pos + move_vec * 6.0, RADIUS) {
                                move_vec
                            } else {
                                self.next_step_toward(view, e.pos).0
                            }
                        } else {
                            self.next_step_toward(view, e.pos).0
                        };
                        input.movement = step;
                        input.run = view.level != Level::Easy;
                    } else if dist < 14.0 {
                        input.movement =
                            (-dir_enemy + side * self.strafe_dir * 0.25).normalize_or_zero();
                        input.run = view.level != Level::Easy;
                    } else if view.next_trigger > 0.06 && view.level != Level::Easy {
                        input.movement = (side * self.strafe_dir).normalize_or_zero();
                        input.run = view.level == Level::Hard;
                    } else {
                        input.movement =
                            (dir_enemy + side * self.strafe_dir * 0.2).normalize_or_zero();
                        input.run = view.level != Level::Easy;
                    }
                } else if view.weapon_class == WeaponClass::Spear {
                    let can_throw = view.throw_ready
                        && view.melee_profile.is_some_and(|p| p.enabled(Module::Throw));
                    let can_brace = view.melee_profile.is_some_and(|p| p.enabled(Module::Brace));
                    let clear_wide =
                        fog::has_line_of_sight(view.board, view.pos, e.pos + side * RADIUS, false)
                            && fog::has_line_of_sight(view.board, view.pos, e.pos - side * RADIUS, false);
                    if !clear_wide || dist > 220.0 {
                        let (step, straight) = self.next_step_toward(view, e.pos);
                        input.movement = step;
                        input.run = view.level != Level::Easy && (straight || dist > 160.0);
                    } else if dist > 80.0 && can_throw && view.level != Level::Easy {
                        let approach = if dist > 165.0 { 0.7 } else { 0.0 };
                        input.movement =
                            self.keep_los_move(view, e.pos, side * 0.7, dir_enemy, approach);
                        input.melee_throw = true;
                    } else if dist > 38.0 && can_brace && view.level == Level::Hard && !can_throw {
                        input.movement =
                            (dir_enemy + side * self.strafe_dir * 0.2).normalize_or_zero();
                        input.run = true;
                        input.melee_brace = true;
                    } else if dist > max_range {
                        input.movement = dir_enemy;
                        input.run = view.level != Level::Easy && dist > max_range + 22.0;
                    } else if dist < 24.0 && view.level != Level::Easy {
                        input.movement =
                            (-dir_enemy + side * self.strafe_dir * 0.6).normalize_or_zero();
                    } else {
                        input.movement = side * self.strafe_dir;
                    }
                } else if dist > max_range {
                    let (step, straight) = self.next_step_toward(view, e.pos);
                    input.movement = step;
                    input.run = view.level != Level::Easy && (straight || dist > view.range * 0.85);
                } else if dist < min_range && view.level != Level::Easy {
                    let back = (-dir_enemy + side * self.strafe_dir * 0.55).normalize_or_zero();
                    let next = view.board.move_body(view.pos, back * 12.0);
                    if view.weapon_class == WeaponClass::Sniper
                        && !view.aim_ready
                        && clear_los
                        && dist > 64.0
                    {
                        if view.level == Level::Hard {
                            input.movement = side * self.strafe_dir * 0.75;
                        } else {
                            input.movement = side * self.strafe_dir * 0.4;
                        }
                    } else if next.distance_squared(view.pos) > 16.0 {
                        input.movement = back;
                        input.run = view.level == Level::Hard && view.weapon_class == WeaponClass::Rifle;
                    } else {
                        input.movement = side * self.strafe_dir;
                    }
                } else if view.level == Level::Hard {
                    if (view.weapon_class == WeaponClass::Sniper
                        && view.aim_ready
                        && view.next_trigger <= 0.08)
                        || (view.next_trigger <= 0.04 && dist > 85.0)
                    {
                        input.movement = Vec2::ZERO;
                    } else {
                        input.movement = side * self.strafe_dir;
                        if view.weapon_class == WeaponClass::Sniper && view.next_trigger > 0.50 {
                            input.run = true;
                        }
                    }
                } else if view.level == Level::Medium {
                    input.movement = side
                        * self.strafe_dir
                        * if view.weapon_class == WeaponClass::Sniper {
                            0.45
                        } else {
                            0.75
                        };
                }

                self.observe_in -= view.dt;
                if self.observe_in <= 0.0 {
                    self.observed_pos = e.pos;
                    self.observed_vel = e.velocity;
                    let interval = skill.reaction * 0.75;
                    self.observe_in = if dist < 64.0 || view.weapon_class.is_melee() {
                        interval.min(0.05)
                    } else {
                        interval
                    };
                } else if view.level != Level::Easy {
                    self.observed_pos += self.observed_vel * view.dt;
                }
                let projectile_speed =
                    if view.weapon_class == WeaponClass::Spear && input.melee_throw {
                        view.melee_profile
                            .map_or(300.0, |p| p.value(MeleeField::MaxSpeed))
                    } else {
                        view.settings.map_or(1800.0, |s| s[Field::Speed])
                    };
                let intercept_t = (dist / projectile_speed.max(120.0)).min(0.45);
                let mut aim_point =
                    self.observed_pos + self.observed_vel * (skill.lead * intercept_t);
                if view.level == Level::Hard {
                    aim_point += side * (enemy_profile.strafe_bias * 2.5);
                    let open_l = fog::has_line_of_sight(
                        view.board,
                        view.pos,
                        e.pos + side * RADIUS,
                        jumping_clear,
                    );
                    let open_r = fog::has_line_of_sight(
                        view.board,
                        view.pos,
                        e.pos - side * RADIUS,
                        jumping_clear,
                    );
                    if open_l != open_r {
                        aim_point += side * if open_l { 0.55 } else { -0.55 };
                    }
                }
                let wobble = (view.time * 3.7 + view.id as f32 * 1.7).sin()
                    * if view.level == Level::Easy {
                        skill.error
                    } else {
                        skill.error.min((RADIUS * 0.45 / dist.max(1.0)).atan())
                    };
                let desired_dir = (aim_point - view.pos)
                    .normalize_or_zero()
                    .rotate(Vec2::from_angle(wobble));
                input.aim = rotate_aim(view.facing, desired_dir, skill.turn, view.dt);
                let angle_err = input
                    .aim
                    .perp_dot(desired_dir)
                    .atan2(input.aim.dot(desired_dir))
                    .abs();

                input.ads = match view.level {
                    Level::Easy => false,
                    Level::Medium => !view.weapon_class.is_melee() && dist > 55.0 && !input.run,
                    Level::Hard => !view.weapon_class.is_melee() && dist <= view.range && !input.run,
                };
                let ads_ok = if jumping_clear {
                    true
                } else {
                    match view.weapon_class {
                        WeaponClass::Sniper => {
                            view.level == Level::Easy
                                || view.aim_ready
                                || (view.level == Level::Hard && dist < 96.0)
                        }
                        WeaponClass::Rifle | WeaponClass::Pistol => {
                            view.level != Level::Hard || dist < 95.0 || view.aim_ready
                        }
                        _ => true,
                    }
                };
                let eff_range = match (view.weapon_class, view.level) {
                    (WeaponClass::Shotgun, Level::Hard) => {
                        if e.hp <= 1.2 || low_cover_tile.is_some() {
                            76.0
                        } else {
                            64.0
                        }
                    }
                    (WeaponClass::Shotgun, Level::Medium) => 76.0,
                    _ => view.range,
                };
                let align_tol = if view.weapon_class.is_melee() && !input.melee_throw {
                    let hit_rad =
                        RADIUS + view.melee_profile.map_or(2.0, |p| p.value(MeleeField::Width));
                    let geom = (hit_rad / dist.max(1.0)).clamp(0.10, 1.25);
                    geom * if view.level == Level::Hard { 0.85 } else { 0.95 }
                } else if view.level == Level::Hard {
                    (RADIUS / dist.max(RADIUS)).clamp(0.006, 0.16)
                } else {
                    0.22
                };
                let los_clear =
                    clear_los || wood_cover || (low_cover_tile.is_some() && jumping_clear);
                let can_hit_now = los_clear && dist <= eff_range;
                let air_dodge_skip =
                    !jumping_clear && e.lift > 9.0 && !view.weapon_class.is_melee();
                // Easy doesn't recognize spawn shield; Medium/Hard don't waste shots into active 3s invulnerability.
                let shield_skip = e.invuln && view.level != Level::Easy;

                if view.weapon_class == WeaponClass::Spear && input.melee_throw {
                    let max_throw_range = view
                        .melee_profile
                        .map_or(240.0, |p| p.value(MeleeField::MaxRange) * 0.92);
                    let charge_target = if view.level == Level::Hard { 0.75 } else { 0.50 };
                    let release = !shield_skip
                        && view.throw_charge >= charge_target
                        && los_clear
                        && angle_err < align_tol
                        && dist <= max_throw_range;
                    if release {
                        input.pressed = true;
                        input.held = true;
                    }
                } else if view.weapon_class == WeaponClass::Spear && input.melee_brace {
                    input.held = !shield_skip && dist < 95.0;
                    input.pressed = false;
                } else {
                    let required_contact =
                        if view.level == Level::Easy && view.weapon_class == WeaponClass::Sniper {
                            skill.reaction + 0.35
                        } else {
                            skill.reaction
                        };
                    let ready = !shield_skip
                        && ads_ok
                        && can_hit_now
                        && !air_dodge_skip
                        && self.contact >= required_contact
                        && angle_err < align_tol
                        && view.next_trigger <= 0.0;
                    input.held = ready;
                    input.pressed = ready;
                }

                if let Some((ammo, cap)) = view.ammo {
                    input.reload = ammo == 0
                        || (view.level == Level::Hard && !clear_los && ammo < cap / 2 && !view.reloading);
                }
                input
            }
            Tactic::Hunt | Tactic::Investigate => {
                let goal = if let Some((_, b)) = memory {
                    b.predicted_pos
                } else {
                    view.pos + self.hit_alert_dir.unwrap_or(view.facing) * 64.0
                };
                let dist_goal = view.pos.distance(goal);
                let (step, straight) = self.next_step_toward(view, goal);
                let look_vec = if let Some((_, b)) = memory
                    && (fog::has_line_of_sight(view.board, view.pos, b.predicted_pos, false)
                        || dist_goal < 170.0)
                {
                    (b.predicted_pos - view.pos).normalize_or_zero()
                } else {
                    self.corner_slice_direction(view, step)
                };
                input.aim = rotate_aim(view.facing, look_vec, skill.turn, view.dt);

                // Sniper active ADS scouting downrange ("狙击枪主动探点") toward distant sound-print / lane.
                let long_clear = fog::ray_distance(view.board, view.pos, look_vec, false, |_| {});
                if view.aim_look > 20.0
                    && view.level != Level::Easy
                    && reload_punish_id.is_none()
                    && self.scout_cooldown <= 0.0
                    && self.scout_timer <= 0.0
                    && (dist_goal > 120.0 || long_clear > 140.0)
                {
                    self.scout_timer = 0.72;
                    self.scout_cooldown = if view.level == Level::Hard { 1.4 } else { 2.8 };
                }

                if self.scout_timer > 0.0 && view.aim_look > 20.0 {
                    input.ads = true;
                    input.movement = if dist_goal > 185.0 { step * 0.45 } else { Vec2::ZERO };
                    input.run = false;
                } else {
                    input.movement = step;
                    input.run = match view.level {
                        Level::Easy => false,
                        Level::Medium => straight && dist_goal > 48.0,
                        Level::Hard => {
                            if reload_punish_id.is_some() {
                                true
                            } else {
                                // Stealth-walk when closing onto a nearby unaware sound-print so we stay silent!
                                let stealth_close = dist_goal < 110.0
                                    && memory.is_some_and(|(_, b)| b.last_seen < view.time - 2.0);
                                !stealth_close && (straight || self.tactic == Tactic::Hunt)
                            }
                        }
                    };
                }

                if let Some(dodge) = jump_dodge_dir {
                    input.jump = true;
                    input.movement = dodge;
                    input.run = true;
                    input.ads = false;
                } else if view.level != Level::Easy
                    && view.lift <= 0.0
                    && view.jump_cooldown <= 0.0
                    && self.low_cover_between(view.board, view.pos, goal).is_some()
                    && self.peek_timer <= 0.0
                {
                    input.jump = true;
                    self.peek_timer = 1.4;
                }

                if view.level == Level::Hard
                    && view.weapon_class == WeaponClass::Sniper
                    && dist_goal > 60.0
                    && dist_goal < 175.0
                {
                    input.ads = true;
                    input.run = false;
                }
                if view.level == Level::Hard
                    && view.weapon_class == WeaponClass::Spear
                    && view.throw_ready
                    && dist_goal < 180.0
                    && view.melee_profile.is_some_and(|p| p.enabled(Module::Throw))
                {
                    input.melee_throw = true;
                }
                if let Some((ammo, cap)) = view.ammo {
                    input.reload = ammo == 0 || (view.level != Level::Easy && ammo * 2 < cap);
                }
                input
            }
            Tactic::Explore => {
                let fresh_callout = self
                    .ally_callout
                    .filter(|(_, _, t)| view.time - *t < 4.5)
                    .map(|(_, p, _)| p);
                let cp_zone = if view.team_state.play_mode == PlayMode::ControlPoint
                    && !view.zones.is_empty()
                {
                    view.zones.iter().min_by(|a, b| {
                        let pa = (
                            a.owner != Some(view.team_state.my_team),
                            a.contested,
                            -view.pos.distance(a.pos),
                        );
                        let pb = (
                            b.owner != Some(view.team_state.my_team),
                            b.contested,
                            -view.pos.distance(b.pos),
                        );
                        pb.0.cmp(&pa.0)
                            .then_with(|| pb.1.cmp(&pa.1))
                            .then_with(|| view.pos.distance(a.pos).total_cmp(&view.pos.distance(b.pos)))
                    })
                } else {
                    None
                };

                if let Some(call_pos) = fresh_callout {
                    let dist = view.pos.distance(call_pos);
                    let (step, straight) = self.next_step_toward(view, call_pos);
                    input.movement = if dist > 20.0 { step } else { Vec2::ZERO };
                    input.run = view.level != Level::Easy && (straight || dist > 64.0);
                    input.aim = rotate_aim(
                        view.facing,
                        if dist < 120.0 {
                            (call_pos - view.pos).normalize_or_zero()
                        } else {
                            self.corner_slice_direction(view, step)
                        },
                        skill.turn,
                        view.dt,
                    );
                    if let Some((ammo, cap)) = view.ammo
                        && ammo < cap
                    {
                        input.reload = true;
                    }
                    input
                } else if let Some(z) = cp_zone {
                    let dist = view.pos.distance(z.pos);
                    if dist > z.radius * 0.58 {
                        let (step, straight) = self.next_step_toward(view, z.pos);
                        input.movement = step;
                        input.run = view.level != Level::Easy && (straight || dist > 56.0);
                        input.aim = rotate_aim(
                            view.facing,
                            self.corner_slice_direction(view, step),
                            skill.turn,
                            view.dt,
                        );
                    } else {
                        let scan_dir = Vec2::from_angle(view.time * 1.45 + (view.id as f32) * 0.7);
                        input.aim = rotate_aim(view.facing, scan_dir, skill.turn, view.dt);
                        if view.aim_look > 20.0 && view.level != Level::Easy {
                            input.ads = true;
                        }
                    }
                    if let Some((ammo, cap)) = view.ammo
                        && ammo < cap
                    {
                        input.reload = true;
                    }
                    input
                } else if view.overwatch_hold {
                    let anchor_tile = self.pick_overwatch_tile(view);
                    let anchor_pos = center(anchor_tile);
                    let dist_anchor = view.pos.distance(anchor_pos);
                    if dist_anchor > 8.0 {
                        let (step, straight) = self.next_step_toward(view, anchor_pos);
                        input.movement = step;
                        input.run = view.level != Level::Easy && straight;
                        input.aim = rotate_aim(
                            view.facing,
                            self.corner_slice_direction(view, step),
                            skill.turn,
                            view.dt,
                        );
                    } else {
                        let scan_dir = Vec2::from_angle(view.time * 1.35);
                        input.aim = rotate_aim(view.facing, scan_dir, skill.turn, view.dt);
                        if view.aim_look > 20.0 && view.level != Level::Easy {
                            input.ads = true;
                        }
                    }
                    if let Some((ammo, cap)) = view.ammo
                        && ammo < cap
                    {
                        input.reload = true;
                    }
                    input
                } else {
                    let goal_tile = self.pick_explore_tile(view);
                let goal = center(goal_tile);
                let (step, straight) = self.next_step_toward(view, goal);
                let desired_look = if view.level == Level::Hard && self.rear_check_timer <= 0.0 {
                    let rear = if step == Vec2::ZERO { -view.facing } else { -step };
                    if self.rear_check_timer <= -0.22 {
                        self.rear_check_timer = 2.6;
                    }
                    rear
                } else {
                    self.corner_slice_direction(view, step)
                };
                input.aim = rotate_aim(view.facing, desired_look, skill.turn, view.dt);

                let long_clear = fog::ray_distance(view.board, view.pos, input.aim, false, |_| {});
                if view.aim_look > 20.0
                    && view.level != Level::Easy
                    && self.scout_cooldown <= 0.0
                    && self.scout_timer <= 0.0
                    && long_clear >= 135.0
                {
                    self.scout_timer = 0.68;
                    self.scout_cooldown = if view.level == Level::Hard { 1.5 } else { 3.0 };
                }
                if self.scout_timer > 0.0 && view.aim_look > 20.0 {
                    input.ads = true;
                    input.movement = Vec2::ZERO;
                    input.run = false;
                } else {
                    input.movement = step;
                    input.run = match view.level {
                        Level::Easy => false,
                        Level::Medium => straight && view.pos.distance(goal) > 40.0,
                        Level::Hard => straight || view.pos.distance(goal) > 56.0,
                    };
                }

                if let Some(dodge) = jump_dodge_dir {
                    input.jump = true;
                    input.movement = dodge;
                    input.run = true;
                    input.ads = false;
                } else if view.level != Level::Easy
                    && view.lift <= 0.0
                    && view.jump_cooldown <= 0.0
                    && self.peek_timer <= 0.0
                    && self
                        .low_cover_between(view.board, view.pos, view.pos + view.facing * 120.0)
                        .is_some()
                {
                    input.jump = true;
                    self.peek_timer = 1.2;
                }

                    if let Some((ammo, cap)) = view.ammo {
                        input.reload = ammo == 0 || (view.level == Level::Hard && ammo * 2 < cap);
                    }
                    input
                }
            }
        };

        if let Some((esc_dir, want_jump)) = self.avoid_hazards(view) {
            input.movement = esc_dir;
            input.run = true;
            input.ads = false;
            if want_jump {
                input.jump = true;
            }
        }
        if view.team_state.play_mode != PlayMode::Legacy
            && view.team_state.my_team_score < view.team_state.enemy_top_score
            && view.visible_enemies.is_empty()
            && view.hp >= 6.5
            && input.movement != Vec2::ZERO
            && !input.ads
        {
            input.run = true;
        }
        if !view.teammates.is_empty()
            && view.time - self.last_radio_sent >= 0.55
            && let Some((sig, pos, sent_at)) = self.pending_order_reply.take()
            && view.time - sent_at <= 2.5
        {
            let decline = (view.hp < 4.2
                && matches!(
                    sig,
                    TeamSignal::EnemySpotted
                        | TeamSignal::FocusTarget
                        | TeamSignal::PushZone
                        | TeamSignal::AssignFlank
                        | TeamSignal::AssignSuppress
                ))
                || (view.ammo.is_some_and(|(cur, _)| cur <= 1)
                    && !view.visible_enemies.is_empty())
                || (matches!(sig, TeamSignal::NeedBackup | TeamSignal::Regroup)
                    && pos.is_some_and(|p| p.distance(view.pos) > 340.0)
                    && view
                        .visible_enemies
                        .iter()
                        .any(|e| e.pos.distance(view.pos) < 120.0))
                || (matches!(sig, TeamSignal::LootDrop | TeamSignal::AssignLoot)
                    && pos.is_some_and(|p| p.distance(view.pos) > 260.0)
                    && view.armor.level.tier() >= 2);
            if decline {
                self.ally_callout = None;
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
            self.last_radio_sent = view.time;
        } else if !view.teammates.is_empty() && view.time - self.last_radio_sent >= 1.25 {
            if view.hp < 5.5 && view.time - view.last_hurt < 0.8 {
                input.team_message = Some(TeamPacket::quick(
                    TeamSignal::NeedBackup,
                    Some(view.pos),
                    None,
                ));
                self.last_radio_sent = view.time;
            } else if let Some(e) = visible_target {
                input.team_message = Some(TeamPacket::quick(
                    TeamSignal::EnemySpotted,
                    Some(e.pos),
                    Some(e.id),
                ));
                self.last_radio_sent = view.time;
            } else if view.team_state.play_mode == PlayMode::ControlPoint
                && view.time - self.last_radio_sent >= 3.5
                && let Some(z) = view
                    .zones
                    .iter()
                    .find(|z| z.owner != Some(view.team_state.my_team) || z.contested)
            {
                input.team_message = Some(TeamPacket::quick(
                    TeamSignal::PushZone,
                    Some(z.pos),
                    None,
                ));
                self.last_radio_sent = view.time;
            }
        }
        input
    }
}

fn rotate_aim(facing: Vec2, desired: Vec2, turn_rate: f32, dt: f32) -> Vec2 {
    let desired = desired.normalize_or_zero();
    if desired == Vec2::ZERO {
        return facing;
    }
    let cur = facing.normalize_or_zero();
    let cur = if cur == Vec2::ZERO { Vec2::X } else { cur };
    let angle = cur.perp_dot(desired).atan2(cur.dot(desired));
    cur.rotate(Vec2::from_angle(angle.clamp(-turn_rate * dt, turn_rate * dt)))
}

fn nearest_floor(board: &Board, target: IVec2) -> Option<IVec2> {
    let side = board.side() as i32;
    let mut best: Option<(i32, IVec2)> = None;
    for y in 0..side {
        for x in 0..side {
            let tile = ivec2(x, y);
            if !board.wall(tile) {
                let d = (tile - target).abs().element_sum();
                if best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, tile));
                }
            }
        }
    }
    best.map(|(_, t)| t)
}
