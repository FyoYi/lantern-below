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
pub const PROTOCOL_VERSION: u16 = 2;
pub const MAX_PACKET_BYTES: usize = 60_000;
pub const MAX_HUMAN_PLAYERS_PER_ROOM: usize = 8;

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
        KillCause::Frag => (1, 0),
        KillCause::Incendiary => (2, 0),
        KillCause::Melee => (3, 0),
    }
}

pub fn kill_cause_from_u8(tag: u8, sub: u8) -> KillCause {
    match tag {
        1 => KillCause::Frag,
        2 => KillCause::Incendiary,
        3 => KillCause::Melee,
        _ => KillCause::Weapon(weapon_from_u8(sub)),
    }
}

/// RLE-encode `Board` cells into compact `(count, cell_u8)` pairs (typically ~150-350 bytes!).
pub fn encode_board_rle(board: &Board) -> (u8, Vec<(u16, u8)>) {
    let side = board.side() as u8;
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

pub fn decode_board_rle(side: u8, rle: &[(u16, u8)]) -> Board {
    let mut board = Board::blank_with_side(usize::from(side).clamp(14, 80));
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
    let env: WirePacket<T> = bincode::deserialize(bytes).ok()?;
    if env.magic != PROTOCOL_MAGIC || env.version != PROTOCOL_VERSION {
        return None;
    }
    Some(env.payload)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomConfig {
    pub seed: u64,
    pub team_preset: u8,      // 0=Solo, 1=Duo, 2=Squad, 3=Custom
    pub target_kills: u16,    // e.g. 20, 30, 50
    pub crate_interval: u16,  // seconds
    pub crate_count: u8,
    pub fog_of_war: bool,
    pub map_players: u8,      // desired map size tier (4..32)
}

impl Default for RoomConfig {
    fn default() -> Self {
        Self {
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
pub const INPUT_JUMP: u16 = 1 << 5;
pub const INPUT_INTERACT: u16 = 1 << 6;
pub const INPUT_HAS_THROW: u16 = 1 << 7;
pub const INPUT_CYCLE_MODE: u16 = 1 << 8;
pub const INPUT_DROP_SPARE: u16 = 1 << 9;
pub const INPUT_HAS_PING: u16 = 1 << 10;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct NetInput {
    pub seq: u32,
    pub ack_event_id: u32,
    pub move_x: i8, // -100..100
    pub move_y: i8,
    pub aim_x: f32,
    pub aim_y: f32,
    pub flags: u16,
    pub switch_slot: u8, // 255 = none
    pub throw_kind: u8,
    pub throw_tx: f32,
    pub throw_ty: f32,
    pub throw_fuse_ms: u16, // 0 = none
    pub ping_signal: u8,
    pub ping_x: f32,
    pub ping_y: f32,
}

impl NetInput {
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
    SelectWeapon(u8),
    SelectThrowable(u8),
    SelectSpawn(NetSpawnChoice),
    RequestDeploy,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ClientPacket {
    Ping { client_time_ms: u32 },
    ListRooms,
    CreateRoom {
        nickname: String,
        skin: u8,
        config: RoomConfig,
    },
    JoinRoom {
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
    HostRemoveSlot {
        slot: u8,
    },
    HostStartMatch,
    HostReturnLobby,
    Input(NetInput),
    PrepAction(NetPrepAction),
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
    pub room_code: String,
    pub local_slot: u8,
    pub seed: u64,
    pub board_side: u8,
    pub board_rle: Vec<(u16, u8)>,
    pub config: RoomConfig,
    pub spawn_points: Vec<(i16, i16)>,
    pub slots: Vec<MatchSlotMeta>,
}

// Fighter visual flags
pub const F_RUNNING: u8 = 1 << 0;
pub const F_RELOADING: u8 = 1 << 1;
pub const F_AIMING: u8 = 1 << 2;
pub const F_BURNING: u8 = 1 << 3;
pub const F_INVULN: u8 = 1 << 4;
pub const F_IN_SMOKE: u8 = 1 << 5;
pub const F_FACING_LEFT: u8 = 1 << 6;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NetFighter {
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
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub height: f32,
    pub is_human: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NetGrenade {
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
    pub slot: u8,
    pub eliminations: u16,
    pub deaths: u16,
    pub damage: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum NetEventKind {
    TileDestroyed { x: i16, y: i16 },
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
        slot: u8,
        weapon: u8,
        x: f32,
        y: f32,
    },
    Reload {
        slot: u8,
        x: f32,
        y: f32,
    },
    FragExplode { x: f32, y: f32 },
    SmokeDeploy { x: f32, y: f32 },
    FireIgnite { x: f32, y: f32 },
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
    pub is_throwable: bool,
    pub item_id: u8,
    pub count: u8,
    pub ammo: u16, // u16::MAX = None
}

impl NetSlotEntry {
    pub fn from_engine(e: SlotEntry) -> Self {
        match e.item {
            SlotItem::Weapon(w) => Self {
                is_throwable: false,
                item_id: weapon_to_u8(w),
                count: e.count,
                ammo: e.ammo.map_or(u16::MAX, u16::from),
            },
            SlotItem::Throwable(g) => Self {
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
                WeaponAttachments::new(),
            )
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NetDrop {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub age: f32,
    pub ttl: f32,
    pub kind_tag: u8, // 0=Weapon, 1=Throwable, 2=Armor, 3=Backpack, 4=Ammo, 5=Attachment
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
            DropItem::Attachment(att) => (5, att.index() as u8, 0),
        };
        Self { id, x, y, age, ttl, kind_tag, a, b }
    }

    pub fn to_item(self) -> DropItem {
        match self.kind_tag {
            0 => DropItem::Slot(SlotEntry::weapon_with(
                weapon_from_u8(self.a),
                (self.b != u16::MAX).then_some(self.b.min(255) as u8),
                WeaponAttachments::new(),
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorldSnapshot {
    pub tick: u32,
    pub ack_input_seq: u32,
    pub time: f32,
    pub prep_timer: f32,
    pub prep_ready_mask: u32,
    pub match_ended: bool,
    pub winner_team: Option<u8>,
    pub local_slot: u8,
    pub local_ammo: u16,
    pub local_mag_cap: u16,
    pub local_reserve_ammo: u16, // u16::MAX = unlimited
    pub local_fire_mode: u8,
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
