use crate::{
    ammo::AmmoCaliber,
    armor::{ArmorLevel, ArmorState},
    attachments::{AttachmentKind, WeaponAttachments},
    bots,
    editor::{
        ai::TeamSignal,
        board::{Board, CellKind, MAX_SLOTS},
        combat::{DropItem, KillCause, Level, Role, SpawnChoice, TeamPreset},
    },
    grenade::{GrenadeKind, SlotEntry, SlotItem},
    gun_settings::FireMode,
    hero::HeroSkin,
    inventory::BackpackKind,
    sim_math::{IVec2, Vec2, ivec2, vec2},
    sound_print::SoundKind,
    weapon::WeaponKind,
};
use serde::{Deserialize, Serialize};

pub const PROTOCOL_MAGIC: u32 = 0x4C42_4D50; // "LBMP"
// v26 adds 10 new real-named firearms (incl. airdrop Groza & Mk14) appended after Frost.
// v28 separates the revised surveys and carries vessel and ice motion.
// The deck anchors and physical atlas changed together. A v28 client
// would render different seats and collide with obsolete walls.
// v35 shares the low-altitude forward-clearance test between prediction
// and authority. v34 can force a diver back toward the wrong shore.
// v36 peers agree on the two solid cells of the West Market booth.
// v37 survival clients and authority both honour the announced squad roster.
// v38 adds solid market stalls across the western firing lane.
// v39 agrees on player-sized clearance at the exact touchdown point.
pub const PROTOCOL_VERSION: u16 = 39;
pub const SIM_HZ: f32 = 60.;
pub const SIM_STEP: f32 = 1. / SIM_HZ;
pub const SNAPSHOT_EVERY_TICKS: u32 = 2;
/// Match the playback jitter window. Keep only endpoints beyond the normal
/// three broadcasts so a delayed snapshot can still retire a predicted round.
pub(crate) const TERMINAL_HISTORY: u32 = 8 * SNAPSHOT_EVERY_TICKS;
pub const MAX_PACKET_BYTES: usize = 60_000;
pub(crate) const MAX_WORLD: usize = 2 * 1024 * 1024;
const CHUNK: usize = 1152;
const FRAGMENT: &[u8; 4] = b"LBF1";

// Compress before splitting. Each snapshot is complete and independent, so a
// missing datagram cannot hold up a later tick or expose a partial loot list.
pub(crate) fn world_datagrams(bytes: &[u8]) -> Vec<Vec<u8>> {
    use std::io::Write;
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(bytes).unwrap();
    let data = encoder.finish().unwrap();
    let crc = crc32fast::hash(&data).to_le_bytes();
    let len = (data.len() as u32).to_le_bytes();
    data.chunks(CHUNK)
        .enumerate()
        .map(|(i, chunk)| [&FRAGMENT[..], &crc, &len, &(i as u16).to_le_bytes(), chunk].concat())
        .collect()
}

#[derive(Default)]
pub(crate) struct WorldAssembly {
    crc: u32,
    data: Vec<u8>,
    received: Vec<bool>,
}
impl WorldAssembly {
    pub fn receive(&mut self, p: &[u8]) -> Option<Vec<u8>> {
        use std::io::Read;
        if !p.starts_with(FRAGMENT) || p.len() < 15 {
            return None;
        }
        let crc = u32::from_le_bytes(p[4..8].try_into().ok()?);
        let len = u32::from_le_bytes(p[8..12].try_into().ok()?) as usize;
        let i = u16::from_le_bytes(p[12..14].try_into().ok()?) as usize;
        let offset = i * CHUNK;
        if len > MAX_WORLD || offset >= len || p.len() != 14 + CHUNK.min(len - offset) {
            return None;
        }
        if self.crc != crc || self.data.len() != len {
            self.crc = crc;
            self.data.resize(len, 0);
            self.received = vec![false; len.div_ceil(CHUNK)];
        }
        self.data[offset..offset + p.len() - 14].copy_from_slice(&p[14..]);
        self.received[i] = true;
        if self.received.contains(&false) || crc32fast::hash(&self.data) != crc {
            return None;
        }
        self.received.fill(false);
        let mut result = Vec::new();
        flate2::read::ZlibDecoder::new(&self.data[..])
            .take(MAX_WORLD as u64 + 1)
            .read_to_end(&mut result)
            .ok()?;
        (result.len() <= MAX_WORLD).then_some(result)
    }
}
pub const MAX_HUMAN_PLAYERS_PER_ROOM: usize = 16;

/// All selectable bot presets for online lobby (index 0 = baseline, 1.. = registered author bots).
pub fn bot_preset_count() -> usize {
    1 + bots::list_packages().len()
}

pub fn bot_preset_name(idx: u8) -> &'static str {
    let i = usize::from(idx);
    if i == 0 {
        "baseline"
    } else {
        bots::list_packages().get(i - 1).copied().unwrap_or("baseline")
    }
}

pub fn bot_preset_role(idx: u8) -> Role {
    let i = usize::from(idx);
    if i == 0 {
        Role::Bot(Level::Hard)
    } else {
        bots::list_packages()
            .get(i - 1)
            .copied()
            .map_or(Role::Bot(Level::Hard), Role::Author)
    }
}

pub fn weapon_to_u8(kind: WeaponKind) -> u8 {
    WeaponKind::ALL
        .iter()
        .position(|&w| w == kind)
        .unwrap_or(0) as u8
}

pub fn weapon_from_u8(v: u8) -> WeaponKind {
    WeaponKind::ALL
        .get(usize::from(v))
        .copied()
        .unwrap_or(WeaponKind::Carbine)
}

pub fn skin_to_u8(skin: HeroSkin) -> u8 {
    skin.index() as u8
}

pub fn skin_from_u8(v: u8) -> HeroSkin {
    HeroSkin::ALL
        .get(usize::from(v))
        .copied()
        .unwrap_or(HeroSkin::Default)
}

pub fn grenade_to_u8(kind: GrenadeKind) -> u8 {
    match kind {
        GrenadeKind::Frag => 0,
        GrenadeKind::Smoke => 1,
        GrenadeKind::Incendiary => 2,
    }
}

pub fn grenade_from_u8(v: u8) -> GrenadeKind {
    match v {
        1 => GrenadeKind::Smoke,
        2 => GrenadeKind::Incendiary,
        _ => GrenadeKind::Frag,
    }
}

pub fn armor_to_u8(level: ArmorLevel) -> u8 {
    match level {
        ArmorLevel::None => 0,
        ArmorLevel::Lv1 => 1,
        ArmorLevel::Lv2 => 2,
        ArmorLevel::Lv3 => 3,
    }
}

pub fn armor_from_u8(v: u8) -> ArmorLevel {
    match v {
        1 => ArmorLevel::Lv1,
        2 => ArmorLevel::Lv2,
        3 => ArmorLevel::Lv3,
        _ => ArmorLevel::None,
    }
}

pub fn team_preset_to_u8(p: TeamPreset) -> u8 {
    match p {
        TeamPreset::Solo => 0,
        TeamPreset::Duo => 1,
        TeamPreset::Squad => 2,
        TeamPreset::Custom => 3,
    }
}

pub fn team_preset_from_u8(v: u8) -> TeamPreset {
    match v {
        1 => TeamPreset::Duo,
        2 => TeamPreset::Squad,
        3 => TeamPreset::Custom,
        _ => TeamPreset::Solo,
    }
}

pub fn kill_cause_to_u8(c: KillCause) -> (u8, u8) {
    match c {
        KillCause::Weapon(w) => (0, weapon_to_u8(w)),
        KillCause::Storm => (4, 0),
        KillCause::Drowning => (5, 0),
        KillCause::Frag => (1, 0),
        KillCause::Incendiary => (2, 0),
        KillCause::Melee => (3, 0),
    }
}

pub fn kill_cause_from_u8(tag: u8, sub: u8) -> KillCause {
    match tag {
        4 => KillCause::Storm,
        5 => KillCause::Drowning,
        1 => KillCause::Frag,
        2 => KillCause::Incendiary,
        3 => KillCause::Melee,
        _ => KillCause::Weapon(weapon_from_u8(sub)),
    }
}

/// RLE-encode `Board` cells into compact `(count, cell_u8)` pairs (typically ~150-350 bytes!).
// v13 optional atlas extension. A zero run cannot denote a legacy layout.
const ISLANDS: [(u16,u8);2] = [(0, 255), (5, 253)];
const FROST: [(u16,u8);2] = [(0,255),(6,253)];
const ATLAS: [(u16,u8);2] = [(0, 255), (4, 253)];
pub fn encode_board_rle(board: &Board) -> (u16, Vec<(u16, u8)>) {
    let side = board.side() as u16;
    if let Some(survey) = board.survey() && board == &survey.map().board {
        use crate::editor::delta::Survey;
        let token = match survey {
            Survey::Frost=>FROST,
            Survey::Delta => ATLAS,
            Survey::Archipelago => ISLANDS,
        };
        return (side, token.to_vec());
    }
    let mut out: Vec<(u16, u8)> = Vec::new();
    for y in 0..i32::from(side) {
        for x in 0..i32::from(side) {
            let v = match board.cell_kind(ivec2(x, y)) {
                CellKind::Void => 0,
                CellKind::Floor => 1,
                CellKind::WoodLow => 2,
                CellKind::WoodHigh => 3,
                CellKind::StoneLow => 4,
                CellKind::StoneHigh => 5,
                CellKind::Boundary => 6,
            };
            if let Some(last) = out.last_mut()
                && last.1 == v
                && last.0 < u16::MAX
            {
                last.0 += 1;
            } else {
                out.push((1, v));
            }
        }
    }
    (side, out)
}

pub fn decode_board_rle(side: u16, rle: &[(u16, u8)]) -> Board {
    if side==384 && rle==FROST{return crate::editor::delta::Survey::Frost.map().board;}
    if side==384 && rle==ISLANDS{return crate::editor::delta::Survey::Archipelago.map().board;}
    if side==384 && rle==ATLAS{return crate::editor::delta::map().board;}
    let mut board = Board::blank_with_side(usize::from(side).clamp(14, 384));
    let s = board.side() as i32;
    let mut idx = 0i32;
    for &(count, v) in rle {
        let kind = match v {
            0 => CellKind::Void,
            1 => CellKind::Floor,
            2 => CellKind::WoodLow,
            3 => CellKind::WoodHigh,
            4 => CellKind::StoneLow,
            5 => CellKind::StoneHigh,
            _ => CellKind::Boundary,
        };
        for _ in 0..count {
            if idx >= s * s {
                return board;
            }
            let x = idx % s;
            let y = idx / s;
            board.set_cell(ivec2(x, y), kind);
            idx += 1;
        }
    }
    board
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WirePacket<T> {
    pub magic: u32,
    pub version: u16,
    pub payload: T,
}

pub fn encode_packet<T: Serialize>(payload: &T) -> Option<Vec<u8>> {
    let env = WirePacket {
        magic: PROTOCOL_MAGIC,
        version: PROTOCOL_VERSION,
        payload,
    };
    bincode::serialize(&env).ok()
}

pub fn decode_packet<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Option<T> {
    decode_limited(bytes, MAX_PACKET_BYTES)
}
pub(crate) fn decode_limited<T: for<'de> Deserialize<'de>>(
    bytes: &[u8],
    limit: usize,
) -> Option<T> {
    use bincode::Options;
    if bytes.len() > limit
        || bytes.len() < 6
        || bytes[..4] != PROTOCOL_MAGIC.to_le_bytes()
        || bytes[4..6] != PROTOCOL_VERSION.to_le_bytes()
    {
        return None;
    }
    let env: WirePacket<T> = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(limit as u64)
        .reject_trailing_bytes()
        .deserialize(bytes)
        .ok()?;
    if env.magic != PROTOCOL_MAGIC || env.version != PROTOCOL_VERSION {
        return None;
    }
    Some(env.payload)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomConfig {
    pub survival: bool,
    pub control_point: bool,
    pub seed: u64,
    pub team_preset: u8,      // 0=Solo, 1=Duo, 2=Squad, 3=Custom
    pub target_kills: u16,    // e.g. 20, 30, 50
    pub crate_interval: u16,  // seconds
    pub crate_count: u8,
    pub fog_of_war: bool,
    pub map_players: u8,      // desired map size tier (4..32)
}

impl RoomConfig {
    /// Both flags true encodes Multiplayer Training Camp (`综合训练基地`) while keeping v25 wire compatibility.
    pub const fn is_training(self) -> bool {
        self.survival && self.control_point
    }

    pub const fn is_survival(self) -> bool {
        self.survival && !self.control_point
    }

    pub const fn is_control_point(self) -> bool {
        !self.survival && self.control_point
    }

    pub const fn is_tdm(self) -> bool {
        !self.survival && !self.control_point
    }

    pub fn training() -> Self {
        Self {
            survival: true,
            control_point: true,
            fog_of_war: false,
            team_preset: 0,
            ..Self::default()
        }
    }
}

impl Default for RoomConfig {
    fn default() -> Self {
        Self {
            survival: false,
            control_point: false,
            seed: 1234567,
            team_preset: 0, // Solo or Duo
            target_kills: 30,
            crate_interval: 22,
            crate_count: 2,
            fog_of_war: true,
            map_players: 8,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoomSummary {
    pub code: String,
    pub host_name: String,
    pub humans: u8,
    pub max_humans: u8,
    pub bots: u8,
    pub in_match: bool,
    pub target_kills: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LobbySlotInfo {
    pub spectator: bool,
    pub slot: u8,
    pub is_human: bool,
    pub is_host: bool,
    pub name: String,
    pub skin: u8,
    pub team: u8,
    pub bot_preset: u8,
    pub ping_ms: u16,
    pub ready: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LobbySnapshot {
    pub profile_name:String,
    pub profile_crc: u32,
    pub custom_map: Option<CustomMap>,
    pub code: String,
    pub your_slot: u8,
    pub is_host: bool,
    pub in_match: bool,
    pub config: RoomConfig,
    pub slots: Vec<LobbySlotInfo>,
}

// Input bitflags packed into u16
pub const INPUT_HELD: u16 = 1 << 0;
pub const INPUT_PRESSED: u16 = 1 << 1;
pub const INPUT_ADS: u16 = 1 << 2;
pub const INPUT_RELOAD: u16 = 1 << 3;
pub const INPUT_RUN: u16 = 1 << 4;
pub const INPUT_DIVE: u16 = 1 << 13;
pub const INPUT_JUMP: u16 = 1 << 5;
pub const INPUT_INTERACT: u16 = 1 << 6;
pub const INPUT_HAS_THROW: u16 = 1 << 7;
pub const INPUT_CYCLE_MODE: u16 = 1 << 8;
pub const INPUT_DROP_SPARE: u16 = 1 << 9;
pub const INPUT_HAS_PING: u16 = 1 << 10;
// v6 already sends the projected pointer in throw_tx/ty. Legacy clients send direction only.
pub const INPUT_POINTER: u16 = 1 << 12;
pub const INPUT_BLOCKED: u16 = 1 << 11;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NetInput {
    pub match_id: u64,
    pub seq: u32,
    pub ack_event_id: u32,
    pub move_x: i8, // -100..100
    pub move_y: i8,
    pub aim_x: f32,
    pub aim_y: f32,
    pub flags: u16,
    pub switch_slot: u8, // 255 = none
    /// Sequence of the original selection, also on piggybacked retries.
    pub switch_seq: u32,
    pub throw_kind: u8,
    pub throw_tx: f32,
    pub throw_ty: f32,
    pub waypoint: Option<[f32; 2]>,
    pub ping_signal: u8,
    pub ping_x: f32,
    pub ping_y: f32,
    /// Original rising edge, repeated only until acknowledged.
    pub reload_seq: u32,
    pub press_seq: u32,
    pub jump_seq: u32,
}

impl Default for NetInput {
    fn default() -> Self {
        Self {
            seq: 0,
            ack_event_id: 0,
            move_x: 0,
            move_y: 0,
            aim_x: 0.,
            aim_y: 0.,
            flags: 0,
            switch_slot: 255,
            switch_seq: 0,
            throw_kind: 0,
            throw_tx: 0.,
            throw_ty: 0.,
            waypoint: None,
            ping_signal: 0,
            ping_x: 0.,
            ping_y: 0.,
            match_id: 0,
            reload_seq: 0,
            press_seq: 0,
            jump_seq: 0,
        }
    }
}

impl NetInput {
    // v6 uses a single projected point. The pointer and release flags are independent:
    // aiming must never synthesize a throw, and legacy throw packets still work.
    pub fn pointer(self) -> Option<Vec2> {
        (self.flags & INPUT_POINTER != 0).then_some(vec2(self.throw_tx, self.throw_ty))
    }

    pub fn throw_target(self) -> Option<Vec2> {
        (self.flags & INPUT_HAS_THROW != 0).then_some(vec2(self.throw_tx, self.throw_ty))
    }

    // Retries keep the original sequence. A newer sample can carry an
    // edge once, but cannot revive it after it has been consumed.
    pub fn filter_edges(&mut self, last: u32) {
        let last = last.max(self.seq.saturating_sub(24));
        self.filter_jump(last);
        self.filter_switch(last);
        if self.reload_seq <= last || self.reload_seq > self.seq {
            self.flags &= !INPUT_RELOAD;
        }
        if self.press_seq <= last || self.press_seq > self.seq {
            self.flags &= !INPUT_PRESSED;
        }
    }

    pub fn filter_jump(&mut self, last: u32) {
        if self.jump_seq <= last || self.jump_seq > self.seq {
            self.flags &= !INPUT_JUMP;
        }
    }

    pub fn filter_switch(&mut self, last_input: u32) {
        if self.switch_seq <= last_input || self.switch_seq > self.seq {
            self.switch_slot = 255;
        }
    }

    pub fn movement_vec(self) -> Vec2 {
        vec2(f32::from(self.move_x) / 100.0, f32::from(self.move_y) / 100.0).clamp_length_max(1.0)
    }

    pub fn aim_vec(self) -> Vec2 {
        vec2(self.aim_x, self.aim_y).normalize_or_zero()
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum NetSpawnChoice {
    Point(u8),
    Ally(u8),
}

impl NetSpawnChoice {
    pub fn to_engine(self) -> SpawnChoice {
        match self {
            Self::Point(i) => SpawnChoice::Point(usize::from(i)),
            Self::Ally(i) => SpawnChoice::Ally(usize::from(i)),
        }
    }

    pub fn from_engine(c: SpawnChoice) -> Self {
        match c {
            SpawnChoice::Point(i) => Self::Point(i as u8),
            SpawnChoice::Ally(i) => Self::Ally(i as u8),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum NetPrepAction {
    BuyShopItem(crate::editor::combat::ShopItem),
    SelectWeapon(u8),
    SelectThrowable(u8),
    SelectSpawn(NetSpawnChoice),
    RequestDeploy,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ClientPacket {
    RecoverMatch,
    Spectate(bool),
    HostSetCustomMap(CustomMap),
    InventoryAction {
        match_id: u64,
        seq: u32,
        action: crate::inventory_action::InventoryAction,
    },
    Ping {
        client_time_ms: u32,
    },
    ListRooms,
    CreateRoom {
        profile_name:String,
        profile_crc: u32,
        nickname: String,
        skin: u8,
        config: RoomConfig,
    },
    JoinRoom {
        spectate: bool,
        code: String,
        nickname: String,
        skin: u8,
    },
    LeaveRoom,
    UpdatePlayer {
        skin: u8,
        team: Option<u8>,
        ready: bool,
    },
    HostSetConfig {
        config: RoomConfig,
    },
    HostAddBot {
        bot_preset: u8,
        team: u8,
    },
    HostTeam{slot:u8,team:u8},
    HostRemoveSlot {
        slot: u8,
    },
    HostStartMatch,
    HostReturnLobby,
    Input(NetInput),
    Deploy {
        match_id: u64,
        seq: u32,
        point: u8,
        ready: bool,
    },
    PrepAction(NetPrepAction),
    ValleyV1,
    ValleyV2,
    Observe { match_id: u64, seq: u32, target: Option<u8> },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MatchSlotMeta {
    pub slot: u8,
    pub is_human: bool,
    pub name: String,
    pub skin: u8,
    pub team: u8,
    pub bot_preset: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MatchInit {
    /// Authoritative line endpoints and final center, in world pixels.
    pub survival_geometry: Option<[[f32; 2]; 3]>,
    pub match_id: u64,
    pub spectator: bool,
    pub room_code: String,
    pub local_slot: u8,
    pub seed: u64,
    pub board_side: u16,
    pub board_rle: Vec<(u16, u8)>,
    pub config: RoomConfig,
    pub spawn_points: Vec<(i16, i16)>,
    pub slots: Vec<MatchSlotMeta>,
}

// Fighter visual flags
pub const F_CONCEALED: u8 = 1 << 7;
pub const F_RUNNING: u8 = 1 << 0;
pub const F_RELOADING: u8 = 1 << 1;
pub const F_AIMING: u8 = 1 << 2;
pub const F_BURNING: u8 = 1 << 3;
pub const F_INVULN: u8 = 1 << 4;
pub const F_IN_SMOKE: u8 = 1 << 5;
pub const F_FACING_LEFT: u8 = 1 << 6;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NetFighter {
    pub guard_skin:u8,pub radio:f32,pub guard_hp:u16,pub treating:bool,
    pub alert:u8,
    pub alert_percent:u8,
    pub diving: bool,
    pub oxygen: f32,
    pub rounds: u8,
    pub reload: Option<f32>,
    pub bolt: Option<f32>,
    pub single_load: bool,
    pub bow_anim: f32,
    pub held: Option<SlotItem>,
    #[serde(with = "attachment_mask")]
    pub held_attachments: WeaponAttachments,
    pub pose: [f32; 4],
    pub melee: crate::spear::Spear,
    pub dagger: crate::weapon::Dagger,
    pub slot: u8,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub aim_x: f32,
    pub aim_y: f32,
    pub hp: f32,
    pub armor_lv: u8,
    pub armor_hp: f32,
    pub lift: f32,
    pub weapon: u8,
    pub anim_row: u8,
    pub anim_col: u8,
    pub flash: u8, // 0..255
    pub flags: u8,
    pub throwable_kind: u8,  // 255 = none
    pub throwable_count: u8,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NetTrail {
    pub weapon: WeaponKind,
    pub tick: u32,
    pub owner: u8,
    pub shot: u32,
    pub lane: u16,
    pub special: Option<WeaponKind>,
    pub terminal: bool,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub height: f32,
    pub is_human: bool,
}

impl NetTrail {
    pub(crate) fn in_history(&self, now: u32) -> bool {
        let ticks = if self.terminal { TERMINAL_HISTORY } else { 3 * SNAPSHOT_EVERY_TICKS };
        now.saturating_sub(self.tick) < ticks
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NetGrenade {
    pub flight_id: u32,
    pub bounces: u8,
    pub kind: u8,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub fuse_left: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NetZone {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub remaining: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NetCrate {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub age: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NetSlotStats {
    pub environment: Option<(u8, f32)>,
    pub slot: u8,
    pub eliminations: u16,
    pub deaths: u16,
    pub damage: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum NetEventKind {
    // Preserve the reliable event sequence without exposing an unseen action.
    Hidden,
    Mechanical {
        tick: u32,
        slot: u8,
        weapon: WeaponKind,
        at: [f32; 2],
        cue: MechanicalCue,
    },
    TileDestroyed {
        x: i16,
        y: i16,
    },
    Kill {
        killer: u8,
        victim: u8,
        cause_tag: u8,
        cause_sub: u8,
        time: f32,
    },
    Damage {
        attacker: u8,
        target: u8,
        units: u32,
    },
    Shot {
        tick: u32,
        shot_id: u32,
        slot: u8,
        weapon: u8,
        x: f32,
        y: f32,
    },
    FragExplode { x: f32, y: f32 },
    SmokeDeploy { x: f32, y: f32 },
    FireIgnite { x: f32, y: f32 },
    ThrowImpact { at: [f32; 2], wall: bool },
    GrenadeBounce { x: f32, y: f32 },
    GrenadeThrow { slot: u8, x: f32, y: f32 },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NetEvent {
    pub id: u32,
    pub kind: NetEventKind,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NetSlotEntry {
    #[serde(with = "attachment_mask")]
    pub attachments: WeaponAttachments,
    pub is_throwable: bool,
    pub item_id: u8,
    pub count: u8,
    pub ammo: u16, // u16::MAX = None
}

impl NetSlotEntry {
    pub fn from_engine(e: SlotEntry) -> Self {
        match e.item {
            SlotItem::Weapon(w) => Self {
                attachments: e.attachments,
                is_throwable: false,
                item_id: weapon_to_u8(w),
                count: e.count,
                ammo: e.ammo.map_or(u16::MAX, u16::from),
            },
            SlotItem::Throwable(g) => Self {
                attachments: e.attachments,
                is_throwable: true,
                item_id: grenade_to_u8(g),
                count: e.count,
                ammo: u16::MAX,
            },
        }
    }

    pub fn to_engine(self) -> SlotEntry {
        if self.is_throwable {
            SlotEntry::throwable(grenade_from_u8(self.item_id), self.count.max(1))
        } else {
            SlotEntry::weapon_with(
                weapon_from_u8(self.item_id),
                (self.ammo != u16::MAX).then_some(self.ammo.min(255) as u8),
                self.attachments,
            )
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NetDrop {
    pub cache: Option<(u64,u64)>,
    #[serde(with = "attachment_mask")]
    pub attachments: WeaponAttachments,
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub age: f32,
    pub ttl: f32,
    pub kind_tag: u8, // 0=Weapon, 1=Throwable, 2=Armor, 3=Backpack, 4=Ammo, 5=Attachment, 6=Medicine, 8=sealed death cache
    pub a: u8,
    pub b: u16,
}

impl NetDrop {
    pub fn from_item(id: u32, x: f32, y: f32, age: f32, ttl: f32, item: DropItem) -> Self {
        let (kind_tag, a, b) = match item {
            DropItem::Slot(e) => match e.item {
                SlotItem::Weapon(w) => (0, weapon_to_u8(w), e.ammo.map_or(u16::MAX, u16::from)),
                SlotItem::Throwable(g) => (1, grenade_to_u8(g), u16::from(e.count)),
            },
            DropItem::Armor(st) => (2, armor_to_u8(st.level), st.durability_units.min(u32::from(u16::MAX)) as u16),
            DropItem::Backpack(bp) => (3, bp.index() as u8, 0),
            DropItem::Ammo { caliber, count } => (4, caliber.index() as u8, count),
            DropItem::Med(m,n)=>(6,m as u8,n.into()),
            DropItem::Attachment(att) => (5, att.index() as u8, 0),
        };
        Self {
            cache: None,
            id,
            x,
            y,
            age,
            ttl,
            kind_tag,
            a,
            b,
            attachments: match item {
                DropItem::Slot(e) => e.attachments,
                _ => Default::default(),
            },
        }
    }

    pub fn to_item(self) -> DropItem {
        match self.kind_tag {
            0 => DropItem::Slot(SlotEntry::weapon_with(
                weapon_from_u8(self.a),
                (self.b != u16::MAX).then_some(self.b.min(255) as u8),
                self.attachments,
            )),
            1 => DropItem::Slot(SlotEntry::throwable(
                grenade_from_u8(self.a),
                (self.b.min(255) as u8).max(1),
            )),
            2 => DropItem::Armor(ArmorState {
                level: armor_from_u8(self.a),
                durability_units: u32::from(self.b),
            }),
            3 => DropItem::Backpack(
                BackpackKind::ALL
                    .get(usize::from(self.a))
                    .copied()
                    .unwrap_or(BackpackKind::Lv1),
            ),
            4 => DropItem::Ammo {
                caliber: AmmoCaliber::ALL
                    .get(usize::from(self.a))
                    .copied()
                    .unwrap_or(AmmoCaliber::Mm556),
                count: self.b.max(1),
            },
            6=>DropItem::Med(crate::inventory::Medicine::ALL[self.a.min(2) as usize],self.b.clamp(1,10) as u8),
            _ => DropItem::Attachment(
                AttachmentKind::ALL
                    .get(usize::from(self.a))
                    .copied()
                    .unwrap_or(AttachmentKind::MuzzleBrake),
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NetDamagedTile {
    pub x: i16,
    pub y: i16,
    pub hp: u16,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NetSoundEvent {
    pub door:u8,
    pub source: u8, // 255 = None
    pub kind: u8,
    pub x: f32,
    pub y: f32,
    pub loudness: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NetTeamPing {
    pub sender: u8,
    pub team: u8,
    pub time: f32,
    pub signal: u8,
    pub has_pos: bool,
    pub x: f32,
    pub y: f32,
}

pub fn fire_mode_to_u8(mode: Option<FireMode>) -> u8 {
    match mode {
        Some(FireMode::Single) => 1,
        Some(FireMode::Burst) => 2,
        Some(FireMode::Auto) => 3,
        None => 0,
    }
}

pub fn fire_mode_from_u8(v: u8) -> Option<FireMode> {
    match v {
        1 => Some(FireMode::Single),
        2 => Some(FireMode::Burst),
        3 => Some(FireMode::Auto),
        _ => None,
    }
}

pub fn sound_kind_to_u8(k: SoundKind) -> u8 {
    match k {
        SoundKind::WalkStep => 0,
        SoundKind::RunStep => 1,
        SoundKind::JumpLand => 2,
        SoundKind::GrenadeBounce => 3,
        SoundKind::Reload => 4,
        SoundKind::Melee => 5,
        SoundKind::Bolt => 6,
        SoundKind::Crate => 7,
        SoundKind::Grenade => 8,
        SoundKind::Gunshot => 9,
        SoundKind::HeavyShot => 10,
        SoundKind::Explosion => 11,
    }
}

pub fn sound_kind_from_u8(v: u8) -> SoundKind {
    match v {
        0 => SoundKind::WalkStep,
        1 => SoundKind::RunStep,
        2 => SoundKind::JumpLand,
        3 => SoundKind::GrenadeBounce,
        4 => SoundKind::Reload,
        5 => SoundKind::Melee,
        6 => SoundKind::Bolt,
        7 => SoundKind::Crate,
        8 => SoundKind::Grenade,
        9 => SoundKind::Gunshot,
        10 => SoundKind::HeavyShot,
        _ => SoundKind::Explosion,
    }
}

pub fn team_signal_to_u8(sig: TeamSignal) -> u8 {
    match sig {
        TeamSignal::EnemySpotted => 0,
        TeamSignal::NeedBackup => 1,
        TeamSignal::PushZone => 2,
        TeamSignal::Regroup => 3,
        TeamSignal::AssignFlank => 4,
        TeamSignal::AssignSuppress => 5,
        TeamSignal::AssignLoot => 6,
        TeamSignal::FocusTarget => 7,
        TeamSignal::LootDrop => 8,
        TeamSignal::AckOrder => 9,
        TeamSignal::DeclineOrder => 10,
        TeamSignal::Custom(c) => 100u8.saturating_add(c),
    }
}

pub fn team_signal_from_u8(v: u8) -> TeamSignal {
    match v {
        0 => TeamSignal::EnemySpotted,
        1 => TeamSignal::NeedBackup,
        2 => TeamSignal::PushZone,
        3 => TeamSignal::Regroup,
        4 => TeamSignal::AssignFlank,
        5 => TeamSignal::AssignSuppress,
        6 => TeamSignal::AssignLoot,
        7 => TeamSignal::FocusTarget,
        8 => TeamSignal::LootDrop,
        9 => TeamSignal::AckOrder,
        10 => TeamSignal::DeclineOrder,
        other => TeamSignal::Custom(other.saturating_sub(100)),
    }
}

/// Private to the receiving seat. No client motion state is accepted upstream.
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct LocalMotion {
    pub ice:[f32;2],
    pub switch_left: f32,
    pub vertical_speed: f32,
    pub last_clear: [f32; 2],
    pub ack_tick: u32,
    pub jump_seq: u32,
    pub jump_tick: u32,
    pub last_shot_tick: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorldSnapshot {
    pub transport:Option<crate::editor::combat::survival::airlift::Flight>,
    pub boats:Vec<crate::editor::combat::survival::fleet::Boat>,
    pub air: crate::editor::combat::survival::Airspace,
    pub observing: Option<u8>,
    pub observe_ack: u32,
    // Target-only bearing in 16 sectors. No hidden entity or distance.
    pub warnings: Vec<(u8,u8,u8)>,
    pub guard_positions: Vec<[f32;2]>,
    pub guard_plan:Option<(u32,Vec<crate::editor::combat::guards::Post>)>,
    pub deploy_ack: u32,
    pub alive_count: u8,
    pub match_id: u64,
    pub landed: Vec<(u8, WeaponKind, [f32; 2], [f32; 2], f32)>,
    pub projectiles: Vec<(WeaponKind, [f32; 2], [f32; 2], f32)>,
    pub control_zones: Vec<NetControlZone>,
    pub team_scores: Vec<f32>,
    pub local_gold: u32,
    pub owned: WeaponKind,
    pub bought_armor: ArmorLevel,
    pub bought_throw: Option<GrenadeKind>,
    pub ammo_packs: u8,
    pub inventory: crate::inventory::PlayerInventory,
    pub tick: u32,
    pub local_shots: u32,
    pub ack_input_seq: u32,
    pub local_motion: LocalMotion,
    pub inventory_ack: u32,
    pub time: f32,
    pub prep_timer: f32,
    pub prep_ready_mask: u64,
    pub match_ended: bool,
    pub winner_team: Option<u8>,
    pub local_slot: u8,
    pub local_ammo: u16,
    pub local_mag_cap: u16,
    pub local_reserve_ammo: u16, // u16::MAX = unlimited
    pub local_fire_mode: u8,
    pub local_thrown: bool,
    pub local_active_slot: u8,
    pub local_loadout: [Option<NetSlotEntry>; 4],
    pub local_pending_weapon: u8,
    pub local_pending_throwable: u8,
    pub local_respawn_timer: f32,
    pub local_selected_spawn: Option<NetSpawnChoice>,
    pub local_locked_weapons: u64,
    pub fighters: Vec<NetFighter>,
    pub ally_spawns: Vec<(u8, u8)>, // (slot, spawn_point_idx) for teammates during prep!
    pub trails: Vec<NetTrail>,
    pub grenades: Vec<NetGrenade>,
    pub fire_zones: Vec<NetZone>,
    pub smoke_zones: Vec<NetZone>,
    pub crates: Vec<NetCrate>,
    pub drops: Vec<NetDrop>,
    pub waypoints: Vec<(u8, [f32; 2])>,
    pub shattered: Vec<(u16, f32)>,
    pub shut: Vec<[u16; 2]>,
    pub damaged_tiles: Vec<NetDamagedTile>,
    pub team_pings: Vec<NetTeamPing>,
    pub sound_events: Vec<NetSoundEvent>,
    pub stats: Vec<NetSlotStats>,
    pub events: Vec<NetEvent>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ServerPacket {
    Pong { client_time_ms: u32 },
    RoomList(Vec<RoomSummary>),
    Error(String),
    Lobby(LobbySnapshot),
    MatchStart(MatchInit),
    Snapshot(WorldSnapshot),
    ReturnedToLobby(LobbySnapshot),
    ValleyV2,
}

pub fn sanitize_nickname(raw: &str) -> String {
    let trimmed: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(16)
        .collect();
    if trimmed.is_empty() {
        "Player".to_owned()
    } else {
        trimmed
    }
}

pub fn sanitize_room_code(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(6)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

const _: usize = MAX_SLOTS;
pub fn _ivec2_check(v: IVec2) -> (i16, i16) {
    (v.x as i16, v.y as i16)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Deployment {
    pub config: RoomConfig,
    pub zone_count: u8,
    pub throwable: GrenadeKind,
    pub crate_pool: u64,
    pub positions: Vec<(WeaponKind, ArmorLevel, u8)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomMap {
    pub deployment: Option<Deployment>,
    pub side: u16,
    pub cells: Vec<(u16, u8)>,
    pub spawns: Vec<(i16, i16)>,
}
impl CustomMap {
    pub fn is_frost(&self)->bool {self.side==384 && self.cells==FROST}
    pub fn is_archipelago(&self)->bool { self.side==384 && self.cells==ISLANDS }
    pub fn decode(&self) -> Option<(Board, Vec<IVec2>)> {
        if !((14..=80).contains(&self.side)||self.side==384 && (self.cells==FROST || self.cells==ATLAS || self.cells==ISLANDS))
            || !(2..=MAX_SLOTS).contains(&self.spawns.len())
            || self.side!=384 && self.cells.iter().any(|&(n, v)| n == 0 || v > 6)
            || self.side!=384 && self.cells.iter().map(|r| usize::from(r.0)).sum::<usize>()
                != usize::from(self.side).pow(2)
        {
            return None;
        }
        if let Some(d) = &self.deployment
            && (d.positions.len() != self.spawns.len()
                || !(1..=3).contains(&d.zone_count)
                || d.positions.iter().any(|(_, _, t)| *t as usize >= MAX_SLOTS))
        {
            return None;
        }
        let board = decode_board_rle(self.side, &self.cells);
        let mut points = Vec::new();
        for &(x, y) in &self.spawns {
            let p = ivec2(i32::from(x), i32::from(y));
            if points.contains(&p) {
                return None;
            }
            points.push(p);
        }
        (board.side() == usize::from(self.side) && board.connected_spawns(&points))
            .then_some((board, points))
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NetControlZone {
    pub id: u32,
    pub pos: [f32; 2],
    pub radius: f32,
    pub remaining: f32,
    pub max_duration: f32,
    pub owner: Option<u8>,
    pub contested: bool,
    pub team_counts: [u8; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MechanicalCue {
    BoltOpen,
    BoltClose,
    MagazineRelease,
    MagazineInsert,
    MagazineSeat,
    ReloadStart,
    ShotgunShellLoad,
    ShotgunPump,
    SniperRoundLoad,
    CrossbowDraw,
    CrossbowLatch,
    SpearPickup,
    SpearThrust,
    DaggerSwing,
    SpearChargeStart,
    SpearChargeFull,
    SpearBrace,
    SpearThrow,
    ModeSelector,
    Equip,
    CarbineDryFire,
    ShotgunDryFire,
    Jump,
    Land,
}
impl MechanicalCue {
    pub fn encode(cue: crate::editor::combat::WeaponCue) -> Option<Self> {
        use crate::{carbine::CarbineSound, editor::combat::WeaponCue, sound_cue::SoundCue};
        Some(match cue {
            WeaponCue::Gun(CarbineSound::BoltOpen) => Self::BoltOpen,
            WeaponCue::Gun(CarbineSound::BoltClose) => Self::BoltClose,
            WeaponCue::Gun(CarbineSound::MagazineRelease) => Self::MagazineRelease,
            WeaponCue::Gun(CarbineSound::MagazineInsert) => Self::MagazineInsert,
            WeaponCue::Gun(CarbineSound::MagazineSeat) => Self::MagazineSeat,
            WeaponCue::Gun(CarbineSound::ReloadStart) => Self::ReloadStart,
            WeaponCue::Action(SoundCue::ShotgunShellLoad) => Self::ShotgunShellLoad,
            WeaponCue::Action(SoundCue::ShotgunPump) => Self::ShotgunPump,
            WeaponCue::Action(SoundCue::SniperRoundLoad) => Self::SniperRoundLoad,
            WeaponCue::Action(SoundCue::CrossbowDraw) => Self::CrossbowDraw,
            WeaponCue::Action(SoundCue::CrossbowLatch) => Self::CrossbowLatch,
            WeaponCue::Action(SoundCue::SpearPickup) => Self::SpearPickup,
            WeaponCue::Action(SoundCue::SpearThrust) => Self::SpearThrust,
            WeaponCue::Action(SoundCue::DaggerSwing) => Self::DaggerSwing,
            WeaponCue::Action(SoundCue::SpearChargeStart) => Self::SpearChargeStart,
            WeaponCue::Action(SoundCue::SpearChargeFull) => Self::SpearChargeFull,
            WeaponCue::Action(SoundCue::SpearBrace) => Self::SpearBrace,
            WeaponCue::Action(SoundCue::SpearThrow { .. }) => Self::SpearThrow,
            WeaponCue::Action(SoundCue::ModeSelector) => Self::ModeSelector,
            WeaponCue::Action(SoundCue::Equip(_)) => Self::Equip,
            WeaponCue::Action(SoundCue::CarbineDryFire) => Self::CarbineDryFire,
            WeaponCue::Action(SoundCue::ShotgunDryFire) => Self::ShotgunDryFire,
            WeaponCue::Action(SoundCue::Jump) => Self::Jump,
            WeaponCue::Action(SoundCue::Land) => Self::Land,
            _ => return None,
        })
    }
    pub fn decode(self, w: WeaponKind) -> crate::editor::combat::WeaponCue {
        use crate::{carbine::CarbineSound, editor::combat::WeaponCue, sound_cue::SoundCue};
        match self {
            Self::BoltOpen => WeaponCue::Gun(CarbineSound::BoltOpen),
            Self::BoltClose => WeaponCue::Gun(CarbineSound::BoltClose),
            Self::MagazineRelease => WeaponCue::Gun(CarbineSound::MagazineRelease),
            Self::MagazineInsert => WeaponCue::Gun(CarbineSound::MagazineInsert),
            Self::MagazineSeat => WeaponCue::Gun(CarbineSound::MagazineSeat),
            Self::ReloadStart => WeaponCue::Gun(CarbineSound::ReloadStart),
            Self::ShotgunShellLoad => WeaponCue::Action(SoundCue::ShotgunShellLoad),
            Self::ShotgunPump => WeaponCue::Action(SoundCue::ShotgunPump),
            Self::SniperRoundLoad => WeaponCue::Action(SoundCue::SniperRoundLoad),
            Self::CrossbowDraw => WeaponCue::Action(SoundCue::CrossbowDraw),
            Self::CrossbowLatch => WeaponCue::Action(SoundCue::CrossbowLatch),
            Self::SpearPickup => WeaponCue::Action(SoundCue::SpearPickup),
            Self::SpearThrust => WeaponCue::Action(SoundCue::SpearThrust),
            Self::DaggerSwing => WeaponCue::Action(SoundCue::DaggerSwing),
            Self::SpearChargeStart => WeaponCue::Action(SoundCue::SpearChargeStart),
            Self::SpearChargeFull => WeaponCue::Action(SoundCue::SpearChargeFull),
            Self::SpearBrace => WeaponCue::Action(SoundCue::SpearBrace),
            Self::SpearThrow => WeaponCue::Action(SoundCue::SpearThrow { power: 1.0 }),
            Self::ModeSelector => WeaponCue::Action(SoundCue::ModeSelector),
            Self::Equip => WeaponCue::Action(SoundCue::Equip(w)),
            Self::CarbineDryFire => WeaponCue::Action(SoundCue::CarbineDryFire),
            Self::ShotgunDryFire => WeaponCue::Action(SoundCue::ShotgunDryFire),
            Self::Jump => WeaponCue::Action(SoundCue::Jump),
            Self::Land => WeaponCue::Action(SoundCue::Land),
        }
    }
}

// v11 uses one bit per model, retaining the two original IDs.
mod attachment_mask {
    use super::*;
    pub fn serialize<S: serde::Serializer>(
        kit: &WeaponAttachments,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        s.serialize_u16(kit.slots.iter().flatten().fold(0, |m, a| m | a.bit()))
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<WeaponAttachments, D::Error> {
        let mask = u16::deserialize(d)?;
        if u32::from(mask) >> AttachmentKind::ALL.len() != 0 {
            return Err(serde::de::Error::custom("unknown attachment"));
        }
        let mut kit = WeaponAttachments::new();
        for a in AttachmentKind::ALL {
            let i = a.slot().index();
            if mask & a.bit() != 0 {
                if kit.slots[i].is_some() {
                    return Err(serde::de::Error::custom("duplicate socket"));
                }
                kit.slots[i] = Some(a);
            }
        }
        Ok(kit)
    }
}

#[cfg(test)]
mod parity_tests {
    #[test]
    fn unified_play_v6_pointer_and_throw_flags_are_independent() {
        for flags in [0, INPUT_POINTER, INPUT_HAS_THROW, INPUT_POINTER | INPUT_HAS_THROW] {
            let input = NetInput { flags, throw_tx: 312.5, throw_ty: 74., ..Default::default() };
            let wire = bincode::serialize(&input).unwrap();
            let decoded: NetInput = bincode::deserialize(&wire).unwrap();
            let point = vec2(312.5, 74.);
            assert_eq!(decoded.pointer(), (flags & INPUT_POINTER != 0).then_some(point));
            assert_eq!(decoded.throw_target(), (flags & INPUT_HAS_THROW != 0).then_some(point));
        }
    }

    use super::*;
    #[test]
    fn server_authoritative_wire_preserves_every_attachment_combination() {
        assert_eq!(AttachmentKind::ALL.len(), 16);
        assert_eq!(AttachmentKind::LightStock.bit(), 0x8000);
        for mask in 0..(1u32 << AttachmentKind::ALL.len()) {
            let mut kit = WeaponAttachments::new();
            for (i, a) in AttachmentKind::ALL.into_iter().enumerate() {
                if mask & (1 << i) != 0 {
                    kit.install(a, [true; 6]).unwrap();
                }
            }
            let entry = SlotEntry::weapon_with(WeaponKind::Carbine, Some(7), kit);
            let slot = NetSlotEntry::from_engine(entry);
            let drop = NetDrop::from_item(9, 1., 2., 0., 10., DropItem::Slot(entry));
            let pkt = encode_packet(&(slot, drop)).unwrap();
            let (slot, drop): (NetSlotEntry, NetDrop) = decode_packet(&pkt).unwrap();
            assert_eq!(slot.to_engine(), entry);
            assert!(matches!(drop.to_item(),DropItem::Slot(s) if s==entry));
        }
    }
    #[test]
    fn server_authoritative_map_requires_consistent_runs_and_spawns() {
        let mut map = CustomMap {
            deployment: None,
            side: 14,
            cells: vec![(196, 1)],
            spawns: vec![(1, 1), (12, 12)],
        };
        assert!(map.decode().is_some());
        map.cells[0].0 = 195;
        assert!(map.decode().is_none());
        map.cells[0].0 = 196;
        map.spawns[1] = (1, 1);
        assert!(map.decode().is_none());
        map.spawns[1] = (-1, 4);
        assert!(map.decode().is_none());
        map.spawns[1] = (12, 12);
        map.cells = vec![(84, 1), (14, 5), (98, 1)];
        assert!(map.decode().is_none());
    }
}

#[cfg(test)]
#[test]
fn unified_play_jump_retries_are_edges_not_held_inputs() {
    let mut packet = NetInput {
        flags: INPUT_HELD | INPUT_JUMP | INPUT_HAS_THROW,
        jump_seq: 7,
        seq: 9,
        ..Default::default()
    };
    packet.filter_jump(6);
    assert_ne!(packet.flags & INPUT_JUMP, 0);
    packet.filter_jump(7);
    assert_eq!(packet.flags, INPUT_HELD | INPUT_HAS_THROW);
    packet.jump_seq = 10;
    packet.flags |= INPUT_JUMP;
    packet.filter_jump(8);
    assert_eq!(packet.flags, INPUT_HELD | INPUT_HAS_THROW);
}

#[cfg(test)]
#[test]
fn unified_play_motion_requires_matching_wire_versions() {
    assert_eq!(PROTOCOL_VERSION,39);
    let old = WirePacket {
        magic: PROTOCOL_MAGIC,
        version: PROTOCOL_VERSION - 1,
        payload: ClientPacket::HostReturnLobby,
    };
    assert!(decode_packet::<ClientPacket>(&bincode::serialize(&old).unwrap()).is_none());
    let bytes = encode_packet(&old.payload).unwrap();
    assert!(matches!(
        decode_packet::<ClientPacket>(&bytes),
        Some(ClientPacket::HostReturnLobby)
    ));
}

#[test]
fn server_authoritative_udp_bulk_loot() {
    use std::net::UdpSocket;
    let mut kit = WeaponAttachments::new();
    kit.install(AttachmentKind::Scope8, [true; 6]).unwrap();
    let item = DropItem::Slot(SlotEntry::weapon_with(WeaponKind::Frost, Some(0), kit));
    let drops: Vec<_> = (0..4096)
        .map(|i| {
            let mut wire = NetDrop::from_item(i, 10., 20., 1., f32::MAX, item);
            wire.cache = Some((1, 1));
            wire
        })
        .collect();
    let raw = encode_packet(&drops).unwrap();
    assert!(raw.len() > MAX_PACKET_BYTES);
    let chunks = world_datagrams(&raw);
    assert!(chunks.len() > 2);
    println!("4096 cache entries, raw={} datagrams={} max={}",raw.len(),chunks.len(),chunks.iter().map(Vec::len).max().unwrap());
    let mut assembly = WorldAssembly::default();
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket
        .set_read_timeout(Some(std::time::Duration::from_secs(2)))
        .unwrap();
    let mut buf = [0; 1400];
    assert!(assembly.receive(&chunks[1]).is_none());
    let result = chunks
        .iter()
        .rev()
        .find_map(|p| {
            socket.send_to(p, socket.local_addr().unwrap()).unwrap();
            let n = socket.recv(&mut buf).unwrap();
            assembly.receive(&buf[..n])
        })
        .unwrap();
    let actual: Vec<NetDrop> = decode_limited(&result, MAX_WORLD).unwrap();
    assert_eq!(actual.len(), drops.len());
    for (i, d) in actual.iter().enumerate() {
        assert_eq!(d.id, i as u32);
        assert_eq!(d.cache, Some((1,1)));
        assert!(matches!(d.to_item(),DropItem::Slot(e) if e.ammo==Some(0)&&e.attachments==kit));
    }
}
