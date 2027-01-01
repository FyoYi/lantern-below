use crate::net::protocol::{CustomMap, NetControlZone};
use crate::{
    armor::ArmorLevel,
    bots,
    carbine::CarbineSound,
    editor::{
        ai::{BotInput, GrenadeThrow, TeamPacket},
        board::{Board, MAX_SLOTS},
        combat::{
            Battle, MatchConfig, MatchMode, MatchRules, PlayMode, Role, Slot, WeaponCue,
            default_crate_pool,
        },
        fog,
    },
    grenade::{SLOT_THROWABLE, SlotItem},
    gun_settings::Tuning,
    net::{
        DEFAULT_SERVER_PORT,
        protocol::{
            ClientPacket, F_AIMING, F_BURNING, F_FACING_LEFT, F_IN_SMOKE, F_INVULN, F_RELOADING,
            F_RUNNING, INPUT_ADS, INPUT_CYCLE_MODE, INPUT_DROP_SPARE, INPUT_HAS_PING,
            INPUT_HELD, INPUT_INTERACT, INPUT_JUMP, INPUT_PRESSED, INPUT_RELOAD,
            INPUT_RUN, LobbySlotInfo, LobbySnapshot, MAX_HUMAN_PLAYERS_PER_ROOM, MAX_PACKET_BYTES,
            MatchInit, MatchSlotMeta, NetCrate, NetDamagedTile, NetDrop, NetEvent, NetEventKind,
            NetFighter, NetGrenade, NetInput, NetPrepAction, NetSlotEntry, NetSlotStats,
            NetSoundEvent, NetSpawnChoice, NetTeamPing, NetTrail, NetZone, RoomConfig,
            RoomSummary, ServerPacket, WorldSnapshot, armor_to_u8, bot_preset_name,
            bot_preset_role, decode_packet, encode_board_rle, encode_packet, fire_mode_to_u8,
            grenade_from_u8, grenade_to_u8, kill_cause_to_u8, sanitize_nickname,
            sanitize_room_code, skin_from_u8, sound_kind_to_u8, team_preset_from_u8,
            team_signal_from_u8, team_signal_to_u8, weapon_from_u8, weapon_to_u8,
        },
    },
    sim_math::{IVec2, Vec2, ivec2, vec2},
    sound_cue::SoundCue,
    sound_print::SoundEvent,
    weapon::WeaponKind,
    weapon_settings::WeaponProfiles,
};
use std::{
    collections::{HashMap, VecDeque},
    net::{SocketAddr, UdpSocket},
    time::{Duration, Instant},
};

const TICK_DT: f32 = crate::net::protocol::SIM_STEP;
use crate::net::protocol::SNAPSHOT_EVERY_TICKS;
const CLIENT_TIMEOUT_SECS: f32 = 12.0;
const MAX_RETAINED_EVENTS: usize = 64;

#[derive(Clone)]
struct HumanMember {
    valley_v2: bool,
    spectator: bool,
    addr: SocketAddr,
    slot: usize,
    name: String,
    skin: u8,
    team: u8,
    ready: bool,
    last_seen: Instant,
    ping_ms: u16,
    observe: (u32, Option<u8>),
    inventory_seq: u32,
    last_input_seq: u32,
    motion: crate::net::protocol::LocalMotion,
    pending_jump: u32,
    input_time: Instant,
    last_ack_event_id: u32,
}

#[derive(Clone)]
struct BotMember {
    slot: usize,
    bot_preset: u8,
    team: u8,
}

struct MatchWorld(Box<crate::game::Game>);
impl std::ops::Deref for MatchWorld {
    type Target = Battle;
    fn deref(&self) -> &Battle {
        self.0.battle.as_deref().unwrap()
    }
}
impl std::ops::DerefMut for MatchWorld {
    fn deref_mut(&mut self) -> &mut Battle {
        self.0.battle.as_deref_mut().unwrap()
    }
}
struct RunningMatch {
    deploy_seq: [u32; MAX_SLOTS],
    match_id: u64,
    battle: MatchWorld,
    starts: Vec<(SocketAddr, MatchInit)>,
    paths: VecDeque<(NetTrail, u64)>,
    shot_count: [u32; MAX_SLOTS],
    tick: u32,
    next_event_id: u32,
    event_ring: VecDeque<(NetEvent, u64)>,
    recent_sounds: Vec<SoundEvent>,
    prev_kill_count: usize,
    ended: bool,
    training_racks: Vec<(Vec2, crate::editor::combat::DropItem)>,
    training_wood_cells: Vec<(IVec2, crate::editor::board::CellKind)>,
    training_replenish_timer: f32,
    training_restore_timer: f32,
    training_restore_flash: f32,
    training_next_drop_id: u32,
    training_dummy_slots: Vec<(usize, IVec2, ArmorLevel)>,
    training_sparring_slots: Vec<(usize, IVec2)>,
    training_respawn_timers: [f32; MAX_SLOTS],
}

fn build_training_racks() -> Vec<(Vec2, crate::editor::combat::DropItem)> {
    crate::editor::combat::facility::armory_racks()
}

impl RunningMatch {
    fn push_event(&mut self, kind: NetEventKind) {
        self.next_event_id = self.next_event_id.wrapping_add(1);
        // Decide at event time. Retransmitting after someone rounds a corner must
        // not reveal the previously hidden muzzle position.
        let source = match kind {
            NetEventKind::Damage { attacker, target, .. } if attacker == target => Some(usize::from(target)),
            NetEventKind::Shot { slot, .. } | NetEventKind::Mechanical { slot, .. }
            | NetEventKind::GrenadeThrow { slot, .. } => Some(usize::from(slot)),
            _ => None,
        };
        let mask = source.map_or(u64::MAX, |slot| {
            self.starts.iter().fold(0u64, |mask, (_, init)| {
                let viewer = usize::from(init.local_slot);
                if init.spectator || viewer == slot || fighter_visible_to_team(
                    &self.battle, viewer, slot, init.config.fog_of_war
                ) { mask | (1u64 << viewer) } else { mask }
            })
        });
        // Keep reliable IDs continuous, but never replay the position of
        // a surface event to someone who was still flying when it happened.
        let mut mask = mask;
        if !matches!(kind, NetEventKind::Kill { .. })
            && let Some(route) = self.battle.flight()
        {
            for pilot in &route.crew {
                mask &= !(1u64 << pilot.slot);
            }
        }
        self.event_ring.push_back((NetEvent { id: self.next_event_id, kind }, mask));
        while self.event_ring.len() > MAX_RETAINED_EVENTS {
            self.event_ring.pop_front();
        }
    }
}

#[cfg(test)]
thread_local! {
    pub(crate) static TEST_SURVIVAL_AUTO_BACKFILL: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}

pub(crate) fn survival_auto_backfill_enabled() -> bool {
    #[cfg(test)]
    {
        TEST_SURVIVAL_AUTO_BACKFILL.get()
    }
    #[cfg(not(test))]
    {
        true
    }
}

struct Room {
    profile_name:String,
    package: crate::transfer::Package,
    custom_map: Option<CustomMap>,
    code: String,
    host_addr: SocketAddr,
    config: RoomConfig,
    humans: Vec<HumanMember>,
    bots: Vec<BotMember>,
    running: Option<RunningMatch>,
}

impl Room {
    fn occupied_slots(&self) -> [bool; MAX_SLOTS] {
        let mut used = [false; MAX_SLOTS];
        for h in &self.humans {
            if h.slot < MAX_SLOTS {
                used[h.slot] = true;
            }
        }
        for b in &self.bots {
            if b.slot < MAX_SLOTS {
                used[b.slot] = true;
            }
        }
        // Disconnected survivors remain in the standings. Late spectators must have their own slots.
        if let Some(rm) = self
            .running
            .as_ref()
            .filter(|m| m.battle.rules.battle().elimination)
        {
            for (slot, fighter) in used.iter_mut().zip(&rm.battle.fighters) {
                *slot |= fighter.is_some();
            }
        }
        used
    }

    fn first_free_slot(&self) -> Option<usize> {
        let used = self.occupied_slots();
        used[..crate::editor::combat::guards::FIRST]
            .iter()
            .position(|&u| !u)
    }

    fn lobby_snapshot_for(&self, viewer: SocketAddr) -> LobbySnapshot {
        let your_slot = self
            .humans
            .iter()
            .find(|h| h.addr == viewer)
            .map_or(0, |h| h.slot as u8);
        let mut slots = Vec::with_capacity(self.humans.len() + self.bots.len());
        for h in &self.humans {
            slots.push(LobbySlotInfo {
                spectator: h.spectator,
                slot: h.slot as u8,
                is_human: true,
                is_host: h.addr == self.host_addr,
                name: h.name.clone(),
                skin: h.skin,
                team: h.team,
                bot_preset: 0,
                ping_ms: h.ping_ms,
                ready: h.ready,
            });
        }
        for b in &self.bots {
            slots.push(LobbySlotInfo {
                spectator: false,
                slot: b.slot as u8,
                is_human: false,
                is_host: false,
                name: bot_preset_name(b.bot_preset).to_owned(),
                skin: crate::net::protocol::skin_to_u8(
                    crate::hero::HeroSkin::for_role(bot_preset_role(b.bot_preset)),
                ),
                team: b.team,
                bot_preset: b.bot_preset,
                ping_ms: 0,
                ready: true,
            });
        }
        slots.sort_by_key(|s| s.slot);
        LobbySnapshot {
            profile_name:self.profile_name.clone(),
            profile_crc: self.package.id,
            custom_map: self.custom_map.clone(),
            code: self.code.clone(),
            your_slot,
            is_host: self.host_addr == viewer,
            in_match: self.running.is_some(),
            config: self.config,
            slots,
        }
    }

    fn directory_entry(&self) -> crate::net::directory::Entry {
        use crate::net::directory::{Entry, State};
        let spectators = self.humans.iter().filter(|h| h.spectator).count();
        let players = self.humans.len() - spectators;
        Entry {
            host:self.humans.iter().find(|h|h.addr==self.host_addr).map(|h|h.name.chars().take(8).collect()).unwrap_or_default(),
            code: self.code.clone(),
            players: players as u8,
            spectators: spectators as u8,
            capacity: MAX_HUMAN_PLAYERS_PER_ROOM as u8,
            bots: self.bots.len() as u8,
            survival: self.config.survival,
            control_point: self.config.control_point,
            // In survival the alternate preset is Archipelago. Delta remains the default.
            frost:self.config.is_survival() && self.custom_map.as_ref().is_some_and(CustomMap::is_frost),
            custom: if self.config.is_survival(){self.custom_map.as_ref().is_some_and(CustomMap::is_archipelago)}else{self.custom_map.is_some()},
            map_players: usize::from(self.config.map_players)
                .max(players + self.bots.len()).clamp(4, MAX_SLOTS) as u8,
            state: match &self.running {
                Some(m) if m.ended => State::Finished,
                Some(_) => State::Playing,
                None if self.humans.len() >= MAX_HUMAN_PLAYERS_PER_ROOM => State::HumanLimit,
                None if self.first_free_slot().is_none() => State::Full,
                None => State::Open,
            },
        }
    }

    fn summary(&self) -> RoomSummary {
        let host_name = self
            .humans
            .iter()
            .find(|h| h.addr == self.host_addr)
            .map_or_else(|| "Host".to_owned(), |h| h.name.clone());
        RoomSummary {
            code: self.code.clone(),
            host_name,
            humans: self.humans.len() as u8,
            max_humans: MAX_HUMAN_PLAYERS_PER_ROOM as u8,
            bots: self.bots.len() as u8,
            in_match: self.running.is_some(),
            target_kills: self.config.target_kills,
        }
    }

    fn start_match(
        &mut self,
        tuning: &Tuning,
        profiles: &WeaponProfiles,
    ) -> Vec<(SocketAddr, MatchInit)> {
        let is_training = self.config.is_training();
        let is_survival = self.config.is_survival();
        if is_training {
            self.config.survival = true;
            self.config.control_point = true;
            self.config.fog_of_war = false;
            self.config.team_preset = 0;
            self.custom_map = None;
            self.bots.clear();
        } else if is_survival {
            self.config.seed = crate::editor::combat::survival::seed();
            self.config.control_point = false;
            self.custom_map.get_or_insert_with(||crate::editor::ruins::Ruin::Delta.packet());
            self.bots.clear();
        }
        let total_participants =
            (self.humans.iter().filter(|h| !h.spectator).count() + self.bots.len()).max(2);
        let desired_players = usize::from(self.config.map_players)
            .max(total_participants)
            .clamp(4, MAX_SLOTS);
        let (mut board, spawn_tiles) = if is_training {
            let mut b = crate::editor::combat::facility::setup().board;
            b.observation_windows = true;
            let mut pts = Vec::new();
            for y in 6..=7 {
                for x in 7..=15 {
                    let t = ivec2(x, y);
                    if !b.blocked(crate::editor::board::center(t), 12.0) {
                        pts.push(t);
                    }
                }
            }
            if pts.is_empty() {
                pts.push(ivec2(10, 6));
            }
            (b, pts)
        } else {
            self.custom_map
                .as_ref()
                .and_then(CustomMap::decode)
                .unwrap_or_else(|| Board::generate_level(self.config.seed, desired_players))
        };
        if is_training {
            board.observation_windows = true;
        }
        let training_wood_cells: Vec<(IVec2, crate::editor::board::CellKind)> = if is_training {
            let mut wood = Vec::new();
            for y in 27..board.side() as i32 {
                for x in 22..board.side() as i32 {
                    let t = ivec2(x, y);
                    let kind = board.cell_kind(t);
                    if kind.destructible() {
                        wood.push((t, kind));
                    }
                }
            }
            wood
        } else {
            Vec::new()
        };

        let deployment = if is_training {
            None
        } else {
            self.custom_map.as_ref().and_then(|m| m.deployment.as_ref())
        };
        let mut slots = [Slot::empty(ivec2(0, 0)); MAX_SLOTS];
        let mut teams = [0u8; MAX_SLOTS];
        let mut meta_slots = Vec::new();
        let mut tile_cursor = 0usize;

        for h in self.humans.iter().filter(|h| !h.spectator) {
            let tile = spawn_tiles
                .get(tile_cursor % spawn_tiles.len().max(1))
                .copied()
                .unwrap_or(ivec2(2, 2));
            tile_cursor += 1;
            let team = if is_training { 0 } else { h.team };
            slots[h.slot] = Slot {
                role: Role::Human,
                weapon: WeaponKind::Carbine,
                tile,
                armor: ArmorLevel::Lv1,
            };
            teams[h.slot] = team;
            meta_slots.push(MatchSlotMeta {
                slot: h.slot as u8,
                is_human: true,
                name: h.name.clone(),
                skin: h.skin,
                team,
                bot_preset: 0,
            });
        }

        for b in &self.bots {
            let tile = spawn_tiles
                .get(tile_cursor % spawn_tiles.len().max(1))
                .copied()
                .unwrap_or(ivec2(2, 2));
            tile_cursor += 1;
            let role = bot_preset_role(b.bot_preset);
            slots[b.slot] = Slot {
                role,
                weapon: WeaponKind::Carbine,
                tile,
                armor: ArmorLevel::Lv1,
            };
            teams[b.slot] = b.team;
            meta_slots.push(MatchSlotMeta {
                slot: b.slot as u8,
                is_human: false,
                name: bot_preset_name(b.bot_preset).to_owned(),
                skin: crate::net::protocol::skin_to_u8(
                    crate::hero::HeroSkin::for_role(role),
                ),
                team: b.team,
                bot_preset: b.bot_preset,
            });
        }

        // Survival auto-backfill: fill all remaining contestant slots (0..guards::FIRST,
        // excluding spectators) with Hard-difficulty Battle Royale rival bots.
        if is_survival && survival_auto_backfill_enabled() {
            let mut blocked = [false; MAX_SLOTS];
            for h in &self.humans {
                if h.spectator && h.slot < MAX_SLOTS {
                    blocked[h.slot] = true;
                }
            }
            for i in 0..crate::editor::combat::guards::FIRST {
                if slots[i].role == Role::Empty && !blocked[i] {
                    let tile = spawn_tiles
                        .get(tile_cursor % spawn_tiles.len().max(1))
                        .copied()
                        .unwrap_or(ivec2(192, 192));
                    tile_cursor += 1;
                    slots[i] = Slot {
                        role: Role::Bot(crate::editor::Level::Hard),
                        weapon: WeaponKind::Carbine,
                        tile,
                        armor: ArmorLevel::None,
                    };
                    let skin = crate::net::protocol::skin_to_u8(
                        crate::editor::combat::survival::bot_skin(i, self.config.seed),
                    );
                    let name = crate::editor::combat::survival::bot_callsign(i, self.config.seed);
                    meta_slots.push(MatchSlotMeta {
                        slot: i as u8,
                        is_human: false,
                        name,
                        skin,
                        team: 0,
                        bot_preset: 0,
                    });
                }
            }
        }

        // Spawn 3 live passive range dummies (Room 1) + 2 sparring bots (Room 3) in free slots
        let mut training_dummy_slots = Vec::new();
        let mut training_sparring_slots = Vec::new();
        if is_training {
            let free_slots: Vec<usize> = (crate::editor::combat::guards::FIRST..MAX_SLOTS)
                .chain(0..crate::editor::combat::guards::FIRST)
                .filter(|&i| slots[i].role == Role::Empty)
                .collect();
            let mut free_iter = free_slots.into_iter();
            let dummy_defs = [
                (ivec2(28, 4), ArmorLevel::Lv1, "靶场 Lv1"),
                (ivec2(32, 4), ArmorLevel::Lv2, "靶场 Lv2"),
                (ivec2(36, 4), ArmorLevel::Lv3, "靶场 Lv3"),
            ];
            for (tile, armor, name) in dummy_defs {
                if !board.blocked(crate::editor::board::center(tile), 12.0)
                    && let Some(slot_idx) = free_iter.next()
                {
                    slots[slot_idx] = Slot {
                        role: Role::Human,
                        weapon: WeaponKind::Carbine,
                        tile,
                        armor,
                    };
                    teams[slot_idx] = 1;
                    meta_slots.push(MatchSlotMeta {
                        slot: slot_idx as u8,
                        is_human: false,
                        name: name.to_owned(),
                        skin: crate::net::protocol::skin_to_u8(crate::hero::HeroSkin::Default),
                        team: 1,
                        bot_preset: 0,
                    });
                    training_dummy_slots.push((slot_idx, tile, armor));
                }
            }
            let sparring_defs = [(ivec2(9, 34), "陪练 A"), (ivec2(13, 34), "陪练 B")];
            for (tile, name) in sparring_defs {
                if !board.blocked(crate::editor::board::center(tile), 12.0)
                    && let Some(slot_idx) = free_iter.next()
                {
                    slots[slot_idx] = Slot {
                        role: Role::Bot(crate::editor::Level::Medium),
                        weapon: WeaponKind::Carbine,
                        tile,
                        armor: ArmorLevel::Lv1,
                    };
                    teams[slot_idx] = 2;
                    meta_slots.push(MatchSlotMeta {
                        slot: slot_idx as u8,
                        is_human: false,
                        name: name.to_owned(),
                        skin: crate::net::protocol::skin_to_u8(
                            crate::hero::HeroSkin::for_role(Role::Bot(crate::editor::Level::Medium)),
                        ),
                        team: 2,
                        bot_preset: 0,
                    });
                    training_sparring_slots.push((slot_idx, tile));
                }
            }
        }
        if let Some(d) = deployment {
            for (m, &(weapon, armor, team)) in meta_slots.iter_mut().zip(&d.positions) {
                let i = m.slot as usize;
                slots[i].weapon = weapon;
                slots[i].armor = armor;
                teams[i] = team;
                m.team = team;
            }
        }
        meta_slots.sort_by_key(|m| m.slot);

        let mut rules = MatchRules::default();
        rules.play_mode = if is_survival {
            PlayMode::Survival
        } else if self.config.is_control_point() {
            PlayMode::ControlPoint
        } else {
            PlayMode::TeamDeathmatch
        };
        rules.team_preset = if is_training {
            crate::editor::combat::TeamPreset::Custom
        } else {
            team_preset_from_u8(self.config.team_preset)
        };
        rules.teams = teams;
        if let Some(d) = deployment {
            rules.zone_count = d.zone_count;
            rules.human_throwable = d.throwable;
        }
        rules.spawn_point_count =
            (desired_players as u8).clamp(4, crate::editor::combat::guards::FIRST as u8);
        if !is_training
            && (is_survival
                || self.config.is_control_point()
                || crate::editor::ruins::Ruin::identify(&board).is_some()
                || rules.team_preset != crate::editor::combat::TeamPreset::Custom)
        {
            rules.apply_for_board(&board, &slots);
            // Sync computed teams back into lobby & MatchSlotMeta!
            for m in &mut meta_slots {
                m.team = rules.teams[usize::from(m.slot)];
            }
            for h in &mut self.humans {
                h.team = rules.teams[h.slot];
            }
            for b in &mut self.bots {
                b.team = rules.teams[b.slot];
            }
        }

        let config = MatchConfig {
            mode: MatchMode::LoadoutDeathmatch,
            target_kills: if is_training {
                u16::MAX
            } else {
                self.config.target_kills.max(5)
            },
            crate_interval: if is_training {
                u16::MAX
            } else {
                self.config.crate_interval.clamp(8, 90)
            },
            crate_count: self.config.crate_count.clamp(1, 6),
            crate_pool: deployment.map_or_else(default_crate_pool, |d| d.crate_pool),
        };

        let setup = crate::editor::Setup {
            board,
            slots,
            config,
            rules,
            seed: self.config.seed,
            fog_of_war: if is_training { false } else { self.config.fog_of_war },
        };
        let mut world = Box::new(crate::game::Game::with_tuning(
            crate::arena::Map::Skirmish(setup),
            *tuning,
            self.package.p.targets,
            profiles.clone(),
        ));
        let battle = world.battle.as_mut().expect("skirmish world");
        let authored = crate::editor::ruins::Ruin::identify(&board).is_some();
        if (self.custom_map.is_some() && !authored) || is_training {
            battle.spawn_points = spawn_tiles;
        }
        // Single-player defaults every human to point zero. Spread online defaults over available spawns.
        if !authored && !battle.spawn_points.is_empty() {
            for (i, h) in self.humans.iter().filter(|h| !h.spectator).enumerate() {
                battle.selected_spawn[h.slot] =
                    Some(crate::editor::combat::SpawnChoice::Point(
                        i % battle.spawn_points.len(),
                    ));
            }
        }
        battle.enable_server_authoritative();
        #[cfg(test)]
        let fixed=crate::editor::combat::survival::TEST_GROUND_START.get();
        #[cfg(not(test))]
        let fixed=false;
        if !fixed { battle.begin_airlift(); }
        for m in &mut meta_slots {
            let s = usize::from(m.slot);
            if s < MAX_SLOTS {
                if is_survival
                    && !m.is_human
                    && s < crate::editor::combat::guards::FIRST
                    && battle
                        .survival
                        .as_ref()
                        .is_some_and(|r| r.custom_bots[s].is_some())
                {
                    m.skin = crate::net::protocol::skin_to_u8(battle.slot_skins[s]);
                    if let Some(custom_name) = battle.slot_name(s) {
                        m.name = custom_name.to_owned();
                    }
                } else {
                    battle.set_slot_skin(s, skin_from_u8(m.skin));
                    battle.set_slot_name(s, Some(m.name.clone()));
                }
            }
        }
        for h in &self.humans {
            battle.set_slot_skin(h.slot, skin_from_u8(h.skin));
            battle.set_slot_name(h.slot, Some(h.name.clone()));
        }
        let training_racks = if is_training {
            battle.prep_timer = 0.0;
            battle.crates.clear();
            for &(slot_idx, _, _) in &training_dummy_slots {
                let name = meta_slots
                    .iter()
                    .find(|m| usize::from(m.slot) == slot_idx)
                    .map(|m| m.name.clone());
                battle.set_slot_name(slot_idx, name);
                battle.set_slot_skin(slot_idx, crate::hero::HeroSkin::Default);
                battle.human_inputs[slot_idx] = Some(BotInput::default());
            }
            for &(slot_idx, _) in &training_sparring_slots {
                let name = meta_slots
                    .iter()
                    .find(|m| usize::from(m.slot) == slot_idx)
                    .map(|m| m.name.clone());
                battle.set_slot_name(slot_idx, name);
            }
            let racks = build_training_racks();
            let mut next_id = 100_000u32;
            for &(pos, item) in &racks {
                battle.drops.push(crate::editor::combat::GroundDrop {
                    death: None,
                    landing: None,
                    id: next_id,
                    origin: pos,
                    pos,
                    item,
                    ttl: f32::MAX,
                    age: 0.0,
                });
                next_id = next_id.wrapping_add(1);
            }
            racks
        } else {
            Vec::new()
        };
        let training_next_drop_id = 100_000u32.wrapping_add(training_racks.len() as u32);

        let (board_side, board_rle) = encode_board_rle(&battle.board);
        let spawn_points: Vec<(i16, i16)> = battle
            .spawn_points
            .iter()
            .map(|p| (p.x as i16, p.y as i16))
            .collect();

        for h in &mut self.humans {
            h.last_ack_event_id = 0;
            h.last_input_seq = 0;
            h.motion = Default::default();
            h.pending_jump = 0;
            h.observe = (0, None);
            h.inventory_seq = 0;
        }

        static NEXT_MATCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let match_id = NEXT_MATCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut inits = Vec::with_capacity(self.humans.len());
        for h in &self.humans {
            inits.push((
                h.addr,
                MatchInit {
                    survival_geometry: battle.survival.as_ref().map(|round| {
                        [round.rich[0], round.rich[1], round.focus].map(|p| p.to_array())
                    }),
                    match_id,
                    spectator: h.spectator,
                    room_code: self.code.clone(),
                    local_slot: h.slot as u8,
                    seed: self.config.seed,
                    board_side,
                    board_rle: board_rle.clone(),
                    config: self.config,
                    spawn_points: spawn_points.clone(),
                    slots: meta_slots.clone(),
                },
            ));
        }

        self.running = Some(RunningMatch {
            deploy_seq: [0; MAX_SLOTS],
            match_id,
            starts: inits.clone(),
            paths: VecDeque::new(),
            shot_count: [0; MAX_SLOTS],
            battle: MatchWorld(world),
            tick: 0,
            next_event_id: 0,
            event_ring: VecDeque::with_capacity(MAX_RETAINED_EVENTS),
            recent_sounds: Vec::new(),
            prev_kill_count: 0,
            ended: false,
            training_racks,
            training_wood_cells,
            training_replenish_timer: 0.0,
            training_restore_timer: 0.0,
            training_restore_flash: 0.0,
            training_next_drop_id,
            training_dummy_slots,
            training_sparring_slots,
            training_respawn_timers: [0.0; MAX_SLOTS],
        });
        inits
    }
}

fn generate_room_code(rng: &mut u64, existing: &HashMap<String, Room>) -> String {
    const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    for _ in 0..64 {
        let mut s = String::with_capacity(4);
        for _ in 0..4 {
            *rng = rng
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let idx = ((*rng >> 32) as usize) % CHARS.len();
            s.push(CHARS[idx] as char);
        }
        if !existing.contains_key(&s) {
            return s;
        }
    }
    "ROOM".to_owned()
}

pub fn net_input_to_seat(ni: NetInput) -> BotInput {
    let throw_grenade = ni.throw_target().map(|target| GrenadeThrow {
        kind: grenade_from_u8(ni.throw_kind),
        target,
        fuse: None, // computed by the authoritative grenade hand
    });
    let team_message = if ni.flags & INPUT_HAS_PING != 0 {
        Some(TeamPacket::quick(
            team_signal_from_u8(ni.ping_signal),
            Some(vec2(ni.ping_x, ni.ping_y)),
            None,
        ))
    } else {
        None
    };
    BotInput {
        movement: ni.movement_vec(),
        aim: ni.aim_vec(),
        held: ni.flags & INPUT_HELD != 0,
        pressed: ni.flags & INPUT_PRESSED != 0,
        ads: ni.flags & INPUT_ADS != 0,
        reload: ni.flags & INPUT_RELOAD != 0,
        run: ni.flags & INPUT_RUN != 0,
        dive: ni.flags & crate::net::protocol::INPUT_DIVE != 0,
        jump: ni.flags & INPUT_JUMP != 0,
        melee_throw: false,
        melee_brace: false,
        interact: ni.flags & INPUT_INTERACT != 0,
        switch_slot: (ni.switch_slot < 4).then_some(usize::from(ni.switch_slot)),
        pickup_replace_slot: None,
        throw_grenade,
        drop_item: None,
        team_message,
    }
}

pub(crate) fn fighter_visible_to_team(battle: &Battle, viewer_slot: usize, target_slot: usize, fog_enabled: bool) -> bool {
    if (battle.airborne(viewer_slot) || battle.airborne(target_slot)) &&
        viewer_slot!=target_slot && !battle.same_team(viewer_slot,target_slot) { return false; }
    if battle.hidden_from(viewer_slot, target_slot) { return false; }
    if !fog_enabled || battle.same_team(viewer_slot, target_slot) {
        return true;
    }
    let Some(target) = battle.fighters[target_slot].as_ref() else {
        return false;
    };
    if target.hp <= 0.0 {
        return false;
    }
    visible_point(battle, viewer_slot, target.pos)
}

fn visible_point(battle: &Battle, viewer_slot: usize, point: Vec2) -> bool {
    let smokes = battle.grenades.smoke_occluders();
    for (i, slot) in battle.fighters.iter().enumerate() {
        let Some(ally) = slot.as_ref() else {
            continue;
        };
        if ally.hp <= 0.0 || battle.airborne(i) || !battle.same_team(viewer_slot, i) {
            continue;
        }
        if ally.pos.distance_squared(point) > 360.0 * 360.0 {
            continue;
        }
        let los = fog::has_line_of_sight(&battle.board, ally.pos, point, ally.lift() > 0.0);
        if !los {
            continue;
        }
        let blocked_by_smoke = smokes.iter().any(|s| {
            let d = point - ally.pos;
            let len2 = d.length_squared();
            if len2 < 1e-4 {
                return false;
            }
            let t = ((s.center - ally.pos).dot(d) / len2).clamp(0.0, 1.0);
            let closest = ally.pos + d * t;
            closest.distance_squared(s.center) <= s.radius * s.radius
        });
        if !blocked_by_smoke {
            return true;
        }
    }
    false
}

pub(crate) fn snapshot_fighter(i: usize, f: &crate::editor::combat::Fighter) -> NetFighter {
    let frame = f.animation.frame();
    let mut flags = if f.concealed() { crate::net::protocol::F_CONCEALED } else { 0 };
    if f.is_running() {
        flags |= F_RUNNING;
    }
    if f.is_reloading() {
        flags |= F_RELOADING;
    }
    if f.aim_pose_val() > 0.25 {
        flags |= F_AIMING;
    }
    if f.burn.is_burning() {
        flags |= F_BURNING;
    }
    if f.invuln_timer > 0.0 {
        flags |= F_INVULN;
    }
    if f.in_smoke {
        flags |= F_IN_SMOKE;
    }
    if f.facing.x < 0.0 {
        flags |= F_FACING_LEFT;
    }
    let (throw_kind, throw_count) = match f.loadout.slots[SLOT_THROWABLE] {
        Some(entry) => match entry.item {
            SlotItem::Throwable(g) => (grenade_to_u8(g), entry.count),
            _ => (255, 0),
        },
        None => (255, 0),
    };
    let vel = f.velocity();
    let pose = f.pose();
    NetFighter {
        guard_skin:0,treating:f.inventory.treatment.using.is_some(),radio:f.patrol.radio,guard_hp:f.patrol.hp,
        alert:f.patrol.alert,
        alert_percent:f.patrol.percent,
        diving: f.diving,
        oxygen: f.oxygen,
        rounds: f.ammo_and_cap().0 as u8,
        reload: f.reload_phase(),
        bolt: f.gun().and_then(|g| g.bolt_progress()),
        single_load: f.gun().is_some_and(|g| g.loading_singly),
        bow_anim: f.bow().map_or(0., |cb| cb.fire_anim),
        held: f.active_item(),
        held_attachments: if matches!(f.active_item(), Some(SlotItem::Weapon(_))) {
            let mut held = f.loadout.active_attachments();
            if f.switch_left() > 0. {
                held.remove(crate::attachments::AttachmentSlot::Tactical);
            }
            held
        } else {
            Default::default()
        },
        melee: f.melee,
        dagger: f.dagger,
        pose: [
            pose.offset.x,
            pose.offset.y,
            pose.direction.x,
            pose.direction.y,
        ],
        slot: i as u8,
        x: f.pos.x,
        y: f.pos.y,
        vx: vel.x,
        vy: vel.y,
        aim_x: f.facing.x,
        aim_y: f.facing.y,
        hp: f.hp,
        armor_lv: armor_to_u8(f.armor.level),
        armor_hp: f.armor.durability_units as f32,
        lift: f.lift(),
        weapon: weapon_to_u8(f.slot.weapon),
        anim_row: frame.row as u8,
        anim_col: frame.column,
        flash: (f.flash.clamp(0.0, 1.0) * 255.0) as u8,
        flags,
        throwable_kind: throw_kind,
        throwable_count: throw_count,
    }
}

fn build_snapshot_for_human(host: bool, fog_of_war: bool, rm: &RunningMatch, human: &HumanMember) -> WorldSnapshot {
    let b = &rm.battle;
    let ls = human.slot;
    let watching = b.rules.battle().elimination
        && (human.spectator || b.fighters[ls].as_ref().is_some_and(|f| !f.alive()));
    let restricted = !human.spectator && !rm.ended && b.follow_squad_only(ls);
    let full_view = human.spectator || (watching && !restricted && b.prep_timer <= 0.);
    let followed = human.observe.1.filter(|_| watching && b.prep_timer <= 0.)
        .and_then(|slot| b.observed_for(usize::from(slot), restricted.then_some(ls)));
    let in_air = b.airborne(ls) || followed.is_some_and(|(i, _)| b.airborne(i));
    let fog_of_war = fog_of_war && !full_view;
    let airborne_view = in_air && !full_view;

    let mut prep_ready_mask = 0u64;
    for i in 0..MAX_SLOTS {
        if b.prep_ready[i] {
            prep_ready_mask |= 1u64 << (i as u32);
        }
    }

    // A spectator connection has an addressable room slot but no assigned
    // team. Its default team number must never grant private channel access.
    let mut ally_spawns = Vec::new();
    if !human.spectator && b.prep_timer > 0.0 {
        for i in 0..MAX_SLOTS {
            if b.fighters[i].is_some()
                && b.same_team(ls, i)
                && let Some(crate::editor::combat::SpawnChoice::Point(pt)) = b.selected_spawn[i]
            {
                ally_spawns.push((i as u8, pt as u8));
            }
        }
    }

    let mut local_ammo = 0u16;
    let mut local_mag_cap = 0u16;
    let mut local_reserve_ammo = u16::MAX;
    let mut local_fire_mode = 0u8;
    let mut local_active_slot = 0u8;
    let mut local_loadout: [Option<NetSlotEntry>; 4] = [None; 4];
    let mut local_pending_weapon = weapon_to_u8(WeaponKind::Carbine);
    let mut local_respawn_timer = 0.0f32;
    if let Some(lf) = b.fighters[ls].as_ref() {
        let (ammo, cap) = if lf.loadout.active_weapon().is_none() {
            (0, 0)
        } else {
            lf.ammo_and_cap()
        };
        local_ammo = ammo;
        local_mag_cap = cap;
        local_reserve_ammo = lf
            .loadout
            .active_weapon()
            .and_then(crate::ammo::AmmoCaliber::for_weapon)
            .map_or(u16::MAX, |cal| lf.inventory.ammo_count(cal));
        local_fire_mode = fire_mode_to_u8(lf.fire_mode());
        local_active_slot = lf.loadout.active.min(3) as u8;
        for s_idx in 0..4 {
            local_loadout[s_idx] = lf.loadout.slots[s_idx].map(NetSlotEntry::from_engine);
        }
        local_pending_weapon = weapon_to_u8(lf.pending_weapon);
        local_respawn_timer = lf.respawn_timer.max(0.0);
    }
    let local_pending_throwable = grenade_to_u8(
        b.pending_throwable[ls].unwrap_or(b.rules.human_throwable),
    );
    let local_selected_spawn = b.selected_spawn[ls].map(NetSpawnChoice::from_engine);
    let mut local_locked_weapons = 0u64;
    for (wi, &wk) in WeaponKind::ALL.iter().enumerate() {
        if wi < 64 && b.is_weapon_locked(ls, wk) {
            local_locked_weapons |= 1u64 << (wi as u32);
        }
    }

    let mut exposed = Vec::new();
    let mut fighters = Vec::new();
    for (i, opt) in b.fighters.iter().enumerate() {
        let Some(f) = opt.as_ref() else {
            continue;
        };
        if i >= crate::editor::combat::guards::FIRST && b.rules.battle().guards && !f.alive() {
            continue;
        }
        let is_self = i == ls;
        let is_ally = b.same_team(ls, i);
        let visible = full_view
            || is_self
            || is_ally
            || rm.ended
            || fighter_visible_to_team(b, ls, i, fog_of_war);
        if !visible {
            if let Some(beam)=b.laser(i,None) {
                beam.visible(|p|visible_point(b,ls,p),|s|exposed.push(NetTrail {
                    tick:rm.tick,weapon:WeaponKind::Carbine,owner:u8::MAX,shot:0,lane:u16::MAX,
                    terminal:s.hit,special:None,x0:s.start.x,y0:s.start.y,x1:s.end.x,y1:s.end.y,
                    height:0.,is_human:false,
                }));
            }
            continue;
        }
        let mut state = snapshot_fighter(i, f);state.guard_skin=crate::net::protocol::skin_to_u8(b.slot_skins[i]);
        if f.loadout.active_weapon().is_none() {
            state.rounds = 0;
        }
        fighters.push(state);
    }

    let local_pos = b.fighters[ls]
        .as_ref()
        .map_or(Vec2::splat(b.board.size() * 0.5), |f| f.pos);

    let mut trails: Vec<NetTrail> = rm.paths.iter().rev()
        .filter(|(_, mask)| mask & (1u64 << ls) != 0)
        .take(256).map(|(path, _)| *path).collect();
    trails.reverse();
    trails.extend(exposed);
    trails.extend(b
        .trails
        .iter()
        .filter(|t| !t.is_player && t.age < 0.032 && (!fog_of_war ||
            (visible_point(b, ls, t.from) && visible_point(b, ls, t.to))))
        .take(24)
        .map(|t| NetTrail {
            tick: rm.tick.saturating_sub((t.age / TICK_DT).round() as u32),
            weapon: WeaponKind::Carbine, owner: u8::MAX, shot: 0, lane: 0, terminal: false, special: None,
            x0: t.from.x,
            y0: t.from.y,
            x1: t.to.x,
            y1: t.to.y,
            height: t.height,
            is_human: t.is_player,
        }));

    let grenades: Vec<NetGrenade> = b
        .grenades
        .active
        .iter()
        .filter(|g| !fog_of_war || visible_point(b, ls, g.pos))
        .map(|g| NetGrenade {
            flight_id: g.flight_id,
            bounces: g.bounces,
            kind: grenade_to_u8(g.kind),
            x: g.pos.x,
            y: g.pos.y,
            z: g.height,
            fuse_left: g.fuse,
        })
        .collect();

    let smoke_zones: Vec<NetZone> = b
        .grenades
        .smokes
        .iter()
        .map(|s| NetZone {
            x: s.pos.x,
            y: s.pos.y,
            radius: s.current_radius(),
            remaining: s.remaining,
        })
        .collect();

    let mut fire_zones = Vec::new();
    for fz in &b.grenades.fires {
        for p in &fz.patches {
            if p.active {
                fire_zones.push(NetZone {
                    x: p.pos.x,
                    y: p.pos.y,
                    radius: p.radius,
                    remaining: p.remaining,
                });
            }
        }
    }

    let crates: Vec<NetCrate> = b
        .crates
        .iter()
        .map(|c| NetCrate {
            id: c.id,
            x: c.pos.x,
            y: c.pos.y,
            age: c.age,
        })
        .collect();

    // The client can select only a living seat, never a world coordinate.
    // Resolve deaths with the same circular order as Battle::observed.
    let origin = if in_air {None} else if watching { followed.map(|(_, f)| f.pos) } else { Some(local_pos) };
    let mut markers = std::collections::HashSet::new();
    let drops: Vec<NetDrop> = b
        .drops
        .iter()
        .filter(|d| d.landing.is_none())
        .filter(|d| {
            (!fog_of_war && !b.rules.battle().elimination)
                || origin.is_some_and(|p| d.pos.distance_squared(p) <= 420.0 * 420.0)
        })
        .filter_map(|d| {
            let mut wire = NetDrop::from_item(d.id, d.pos.x, d.pos.y, d.age, d.ttl, d.item);
            if let Some(key) = d.death {
                wire.cache = Some(key);
                if human.spectator || !b.fighters[ls].as_ref().is_some_and(|f| f.alive() && b.loot_reachable(f.pos, d.pos)) {
                    if !markers.insert(key) || (fog_of_war && !visible_point(b, ls, d.pos)) {
                        return None;
                    }
                    wire.id = u32::MAX;
                    wire.kind_tag = 8;
                    wire.attachments = Default::default();
                    wire.a = 0;
                    wire.b = 0;
                }
            }
            Some(wire)
        })
        .collect();

    let shut = b.board.house_doors().iter()
        .filter(|&&t| b.board.cell_kind(t) == crate::editor::board::CellKind::StoneHigh)
        .map(|t| [t.x as u16, t.y as u16]).collect();
    let damaged = |tile: IVec2| {
        let hp = b.obstacle_hp(tile);
        (hp < b.board.obstacle_max_hp(tile) || hp == 0).then_some(NetDamagedTile {
            x: tile.x as i16,
            y: tile.y as i16,
            hp,
        })
    };
    let mut damaged_tiles: Vec<_> = b
        .wounded_obstacles
        .iter()
        .copied()
        .filter_map(damaged)
        .collect();
    // The reserved maximum HP value marks a scorch, never a collision update.
    damaged_tiles.extend(b.scorched.iter().map(|t| NetDamagedTile {
        x: t.x as i16,
        y: t.y as i16,
        hp: u16::MAX,
    }));
    if rm.training_restore_flash > 0.0 {
        for &(tile, kind) in &rm.training_wood_cells {
            if b.board.cell_kind(tile) == kind {
                damaged_tiles.push(NetDamagedTile {
                    x: tile.x as i16,
                    y: tile.y as i16,
                    hp: kind.max_hp(),
                });
            }
        }
    }

    let team_pings: Vec<NetTeamPing> = b
        .team_chat_log
        .iter()
        .filter(|m| !human.spectator && b.same_team(m.sender, ls) && b.time - m.time <= 4.0)
        .map(|m| NetTeamPing {
            sender: m.sender as u8,
            team: m.team,
            time: m.time,
            signal: team_signal_to_u8(m.packet.signal),
            has_pos: m.packet.pos.is_some(),
            x: m.packet.pos.map_or(0.0, |p| p.x),
            y: m.packet.pos.map_or(0.0, |p| p.y),
        })
        .collect();

    let sound_events: Vec<NetSoundEvent> = rm
        .recent_sounds
        .iter()
        .filter(|s| {
            if s.source == Some(ls)
                && !matches!(
                    s.kind,
                    crate::sound_print::SoundKind::Crate | crate::sound_print::SoundKind::Explosion
                )
                && !(matches!(
                        s.kind,
                        crate::sound_print::SoundKind::WalkStep
                            | crate::sound_print::SoundKind::RunStep
                    ))
            {
                return false;
            }
            let r = s.loudness.max(40.0);
            s.pos.distance_squared(local_pos) <= r * r
        })
        .take(20)
        .map(|s| {
            let heard = if fog_of_war && !visible_point(b, ls, s.pos) {
                (s.pos / 32.).floor() * 32. + Vec2::splat(16.)
            } else { s.pos };
            NetSoundEvent {
                door: if matches!(
                    s.kind,
                    crate::sound_print::SoundKind::Gunshot
                        | crate::sound_print::SoundKind::HeavyShot
                ) && s
                    .source
                    .and_then(|i| b.fighters.get(i)?.as_ref())
                    .is_some_and(|f| f.loadout.active_attachments().suppressed())
                {
                    4
                } else {
                    s.door
                },
                source: s
                    .source
                    .filter(|&id| fighter_visible_to_team(b, ls, id, fog_of_war))
                    .map_or(255, |id| id as u8),
                kind: sound_kind_to_u8(s.kind),
                x: heard.x,
                y: heard.y,
                loudness: s.loudness,
            }
        })
        .collect();

    let mut stats = Vec::new();
    for i in 0..MAX_SLOTS {
        if b.fighters[i].is_some() {
            let st = b.stats[i];
            stats.push(NetSlotStats {
                environment: st.environment.map(|(cause, t)| (kill_cause_to_u8(cause).0, t)),
                slot: i as u8,
                eliminations: st.eliminations,
                deaths: st.deaths,
                damage: st.damage,
            });
        }
    }

    let events: Vec<NetEvent> = rm
        .event_ring
        .iter()
        .filter(|(e, _)| e.id > human.last_ack_event_id)
        .map(|&(e, mask)| if mask & (1u64 << ls) != 0 { e } else {
            NetEvent { id: e.id, kind: NetEventKind::Hidden }
        })
        .collect();

    let mut out = WorldSnapshot {
        transport:b.flight().cloned().map(|mut f|{
            f.crew.retain(|a| full_view || a.slot as usize==ls || b.same_team(ls,a.slot as usize));
            f
        }).filter(|r|!r.crew.is_empty()),
        boats:b.survival.iter().flat_map(|r|&r.boats)
            .filter(|v|v.line.is_some() || human.spectator || !fog_of_war || v.seats.contains(&Some(ls as u8)) || visible_point(b,ls,v.pos()))
            .map(|v|{let mut v=v.clone();for seat in &mut v.seats{if seat.is_some_and(|s|!fighters.iter().any(|f|f.slot==s)){*seat=None;}}v}).collect(),
        air: b.survival.as_ref().map(|r|r.air.clone()).unwrap_or_default(),
        match_id: rm.match_id,
        landed: b.drops.iter().filter_map(|d| {
            let (owner, dir, height) = d.landing?;
            if fog_of_war && !visible_point(b, ls, d.pos) { return None; }
            let crate::editor::combat::DropItem::Slot(entry) = d.item else { return None };
            let SlotItem::Weapon(w) = entry.item else { return None };
            Some((owner as u8, w, d.pos.to_array(), dir.to_array(), height))
        }).collect(),
        projectiles: b
            .bullets_snapshot()
            .iter()
            .filter(|p| {
                !p.owner_is_human && p.traveled >= p.visible_after && (!fog_of_war || visible_point(b, ls, p.pos))
            })
            .filter_map(|p| Some((p.special?, p.pos.to_array(), p.dir.to_array(), p.height)))
            .take(128)
            .collect(),
        control_zones: b
            .zones
            .iter()
            .map(|z| NetControlZone {
                id: z.id,
                pos: z.pos.to_array(),
                radius: z.radius,
                remaining: z.remaining,
                max_duration: z.max_duration,
                owner: z.owner,
                contested: z.contested,
                team_counts: z.team_counts,
            })
            .collect(),
        team_scores: b.team_scores.to_vec(),
        local_gold: b.gold[ls],
        owned: b.owned_weapon[ls],
        bought_armor: b.pending_armor[ls],
        bought_throw: b.pending_throwable[ls],
        ammo_packs: b.pending_ammo_packs[ls],
        tick: rm.tick,
        local_shots: rm.shot_count[human.slot],
        ack_input_seq: human.last_input_seq,
        local_motion: if human.spectator {
            Default::default()
        } else {
            let (vertical_speed, clear) = b.local_motion(ls).unwrap_or_default();
            crate::net::protocol::LocalMotion {
                ice:b.ice_motion(ls),
                vertical_speed,
                last_clear: clear.to_array(),
                switch_left: b.fighters[ls].as_ref().map_or(0., |f| f.switch_left()),
                ..human.motion
            }
        },
        observing: followed.map(|(i, _)| i as u8),
        observe_ack: human.observe.0,
        warnings: if b.rules.battle().guards && !human.spectator {
            b.guard_warnings(ls)
        } else {
            vec![]
        },
        guard_positions: if host && !in_air && !restricted && b.rules.battle().guards && b.prep_timer <= 0. {
            b.patrol_positions()
        } else {
            vec![]
        },
        guard_plan: b
            .survival
            .as_ref()
            .filter(|_| host && b.prep_timer > 0.)
            .map(|r| (r.revision, r.posts.clone())),
        deploy_ack: rm.deploy_seq[ls],
        alive_count: b.survivors() as u8,
        inventory_ack: human.inventory_seq,
        time: b.time,
        prep_timer: b.prep_timer,
        prep_ready_mask,
        match_ended: rm.ended,
        winner_team: if rm.ended { b.winning_team() } else { None },
        local_slot: ls as u8,
        local_ammo,
        local_mag_cap,
        local_reserve_ammo,
        local_fire_mode,
        local_thrown: b.fighters[ls].as_ref().is_some_and(|f| f.loadout.thrown),
        local_active_slot,
        inventory: b.fighters[human.slot]
            .as_ref()
            .map(|f| f.inventory.clone())
            .unwrap_or_default(),
        local_loadout,
        local_pending_weapon,
        local_pending_throwable,
        local_respawn_timer,
        local_selected_spawn,
        local_locked_weapons,
        fighters,
        ally_spawns,
        trails,
        grenades,
        fire_zones,
        smoke_zones,
        crates,
        drops,
        waypoints: b
            .marks
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                !human.spectator && *i != ls && b.same_team(*i, ls)
            })
            .filter_map(|(i, m)| m.map(|p| (i as u8, p.to_array())))
            .collect(),
        shattered: b.shattered.clone(),
        shut,
        damaged_tiles,
        team_pings,
        sound_events,
        stats,
        events,
    };
    if airborne_view {
        // A teammate on land can still see their own surroundings. Their
        // vision and the no-fog switch must not turn a pilot into a scout.
        // Keep public timetables, the kill feed, squad and flight state.
        out.fighters.retain(|f| f.slot as usize == ls || b.same_team(ls, f.slot as usize));
        out.boats.retain(|v| v.line.is_some());
        out.warnings.clear();
        out.trails.clear();
        out.sound_events.clear();
        out.landed.clear();
        out.projectiles.clear();
        out.grenades.clear();
        out.fire_zones.clear();
        out.smoke_zones.clear();
        out.crates.clear();
        out.shattered.clear();
        out.damaged_tiles.clear();
        out.shut = b.board.house_doors().iter().map(|t| [t.x as u16,t.y as u16]).collect();
        for e in &mut out.events {
            if !matches!(e.kind, NetEventKind::Kill { .. }) {
                e.kind = NetEventKind::Hidden;
            }
        }
    }
    out
}

fn send_pkt(socket: &UdpSocket, addr: SocketAddr, pkt: &ServerPacket) {
    if let Some(bytes) = encode_packet(pkt) {
        if bytes.len() > 12_000 {
            for part in crate::net::protocol::world_datagrams(&bytes) {
                let _ = socket.send_to(&part, addr);
            }
        } else {
            let _ = socket.send_to(&bytes, addr);
        }
    }
}

fn broadcast_lobby(socket: &UdpSocket, room: &Room) {
    for h in &room.humans {
        let snap = room.lobby_snapshot_for(h.addr);
        send_pkt(socket, h.addr, &ServerPacket::Lobby(snap));
    }
}

pub fn dedicated() {
    let mut port = std::env::var("LANTERN_PORT")
        .ok()
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(DEFAULT_SERVER_PORT);
    let args: Vec<String> = std::env::args().collect();
    for i in 0..args.len() {
        if args[i] == "--port"
            && let Some(val) = args.get(i + 1).and_then(|s| s.parse::<u16>().ok())
        {
            port = val;
        }
    }

    let bind_addr = if args.iter().any(|arg| arg == "--loopback") {
        format!("127.0.0.1:{port}")
    } else {
        format!("0.0.0.0:{port}")
    };
    let socket = UdpSocket::bind(&bind_addr).expect("bind lantern-server UDP socket");
    socket
        .set_nonblocking(true)
        .expect("set lantern-server nonblocking");

    println!(
        "[lantern-server] listening on udp://{bind_addr} | bots registered: {}",
        bots::list_packages().len()
    );

    serve(socket, None);
}

pub(crate) struct Local {
    #[cfg(test)]
    pub empty_lobby: bool,
    pub owner: SocketAddr,
    pub stop: std::sync::mpsc::Receiver<()>,
    pub addresses: Vec<(std::net::Ipv4Addr, std::net::Ipv4Addr)>,
}

pub(crate) fn serve(socket: UdpSocket, local: Option<Local>) {
    serve_loop(socket, local, #[cfg(test)] None)
}

pub(crate) fn serve_loop(socket: UdpSocket, local: Option<Local>,
    #[cfg(test)] probe_stop: Option<std::sync::mpsc::Receiver<()>>) {
    let mut service = crate::transfer::Service::new(local.is_none());
    use crate::net::directory::Index;
    let mut directory = Index::default();
    let mut budget = 32;
    let mut window = Instant::now();
    let mut valley = HashMap::new();
    let mut rooms: HashMap<String, Room> = HashMap::new();
    let mut addr_to_room: HashMap<SocketAddr, String> = HashMap::new();
    let mut rng_state: u64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
        ^ 0x9E37_79B9_7F4A_7C15;

    let mut recv_buf = vec![0u8; MAX_PACKET_BYTES];
    let tick_dur = Duration::from_secs_f32(TICK_DT);
    let mut next_tick = Instant::now();
    let profile_ticks=std::env::var_os("LANTERN_TICK_METRICS").is_some();
    let mut samples=Vec::new();
    let mut last_cleanup = Instant::now();

    loop {
        #[cfg(test)]
        if probe_stop.as_ref().is_some_and(|stop| stop.try_recv() != Err(std::sync::mpsc::TryRecvError::Empty)) {
            return;
        }
        if let Some(lan) = &local {
            if lan.stop.try_recv() != Err(std::sync::mpsc::TryRecvError::Empty)
                || rooms.values().any(|r| r.host_addr != lan.owner)
            {
                close_lan(&socket, &addr_to_room);
                return;
            }
            if window.elapsed() >= Duration::from_secs(1) {
                window = Instant::now();
                budget = 32;
            }
        }
        for _ in 0..128 {
            match socket.recv_from(&mut recv_buf) {
                Ok((len, src)) => {
                    if let Some(lan) = &local {
                        if !crate::net::lan::allowed(src, &lan.addresses) { continue; }
                        if let Some(query) = crate::net::lan::query(&recv_buf[..len]) {
                            if budget > 0 && let Some(room) = rooms.values().next() {
                                budget -= 1;
                                let mut info = room.summary();
                                if room.first_free_slot().is_none() { info.max_humans = info.humans; }
                                let _ = socket.send_to(&crate::net::lan::reply(query, &info), src);
                            }
                            continue;
                        }
                    }
                    let room = addr_to_room.get(&src).and_then(|code| rooms.get(code));
                    if service.handle(&socket, src, &recv_buf[..len], room.map(|r| &r.package)) {
                        continue;
                    }
                    if Index::query(&recv_buf[..len]) {
                        if local.is_none() && let Some(reply) = directory.answer(src, &recv_buf[..len], || {
                            rooms.values().map(Room::directory_entry).collect()
                        }) {
                            let _ = socket.send_to(&reply, src);
                        }
                        continue;
                    }
                    let Some(pkt) = decode_packet::<ClientPacket>(&recv_buf[..len]) else {
                        // Since v23 the error envelope has been stable. Send only
                        // the version tag and never parse an older gameplay payload.
                        let current = crate::net::protocol::PROTOCOL_VERSION;
                        if len >= 21 && recv_buf[..4] == crate::net::protocol::PROTOCOL_MAGIC.to_le_bytes()
                            && (23..current).contains(&u16::from_le_bytes([recv_buf[4],recv_buf[5]]))
                            && let Some(mut reply) = encode_packet(&ServerPacket::Error(format!("v{current}")))
                        {
                            reply[4..6].copy_from_slice(&recv_buf[4..6]);
                            let _ = socket.send_to(&reply, src);
                        }
                        continue;
                    };
                    if let Some(lan) = &local {
                        match &pkt {
                            ClientPacket::LeaveRoom if src == lan.owner => {
                                close_lan(&socket, &addr_to_room);
                                return;
                            }
                            ClientPacket::CreateRoom { .. } if src != lan.owner => continue,
                            ClientPacket::JoinRoom { .. } if src == lan.owner => continue,
                            ClientPacket::CreateRoom { .. } | ClientPacket::JoinRoom { .. }
                                if addr_to_room.contains_key(&src) => {
                                    let room = &rooms[&addr_to_room[&src]];
                                    send_pkt(&socket, src, &ServerPacket::Lobby(room.lobby_snapshot_for(src)));
                                    continue;
                                }
                            _ => {}
                        }
                    }
                    let _scope = crate::profile::enter(room.map(|r| r.package.p.clone()));
                    let now = Instant::now();
                    if let Some(code) = addr_to_room.get(&src)
                        && let Some(room) = rooms.get_mut(code)
                        && let Some(h) = room.humans.iter_mut().find(|h| h.addr == src)
                    {
                        if matches!(pkt,ClientPacket::ValleyV2) { send_pkt(&socket,src,&ServerPacket::ValleyV2); h.valley_v2 = true; continue; }
                        h.last_seen = now;
                    }

                    match pkt {
                        ClientPacket::ValleyV1 => {},
                        ClientPacket::ValleyV2 => {
                            send_pkt(&socket,src,&ServerPacket::ValleyV2);
                            if valley.len()>4096 {valley.retain(|_,t:&mut std::time::Instant| t.elapsed().as_secs()<15);}
                            if valley.len()<8192 {valley.insert(src,std::time::Instant::now());}
                        }
                        ClientPacket::RecoverMatch => {
                            if let Some(room) =
                                addr_to_room.get(&src).and_then(|code| rooms.get(code))
                            {
                                if let Some(rm) = &room.running {
                                    if let Some((_, init)) =
                                        rm.starts.iter().find(|(addr, _)| *addr == src)
                                    {
                                        send_pkt(
                                            &socket,
                                            src,
                                            &ServerPacket::MatchStart(init.clone()),
                                        );
                                    }
                                } else {
                                    send_pkt(
                                        &socket,
                                        src,
                                        &ServerPacket::ReturnedToLobby(
                                            room.lobby_snapshot_for(src),
                                        ),
                                    );
                                }
                            }
                        }
                        ClientPacket::Ping { client_time_ms } => {
                            send_pkt(&socket, src, &ServerPacket::Pong { client_time_ms });
                        }
                        ClientPacket::ListRooms => {
                            // Old v8 renders only the first seven. Keep that preview
                            // available without sending a fragmented directory.
                            if !directory.allow(src, 16) { continue; }
                            let mut ordered: Vec<_> = rooms.values().collect();
                            ordered.sort_unstable_by_key(|r| &r.code);
                            let mut list: Vec<_> = ordered.into_iter().take(40).map(Room::summary).collect();
                            if list.len() == rooms.len() && let Some(bytes) =
                                encode_packet(&ServerPacket::RoomList(list.clone()))
                                && bytes.len() <= 1024 {
                                let _ = socket.send_to(&bytes, src);
                            } else {
                                list.truncate(7);
                                send_pkt(&socket, src, &ServerPacket::RoomList(list));
                                send_pkt(&socket, src, &ServerPacket::Error(
                                    "旧版仅预览前七间，请更新客户端查看全部".into()));
                            }
                        }
                        ClientPacket::CreateRoom {
                            profile_name,profile_crc,
                            nickname,
                            skin,
                            config,
                        } => {
                            let Some(package) = service.take(src, profile_crc) else {
                                continue;
                            };
                            if let Some(r) = addr_to_room.get(&src).and_then(|code| rooms.get(code))
                                && r.host_addr == src
                                && r.package.id == profile_crc
                            {
                                broadcast_lobby(&socket, r);
                                continue;
                            }
                            // Leave previous room if any
                            if let Some(old_code) = addr_to_room.remove(&src) {
                                remove_human_from_room(&socket, &mut rooms, &old_code, src);
                            }
                            let code = generate_room_code(&mut rng_state, &rooms);
                            let name = sanitize_nickname(&nickname);
                            let mut room = Room {
                                profile_name:sanitize_nickname(&profile_name),
                                package,
                                custom_map: config
                                    .is_survival()
                                    .then(|| crate::editor::ruins::Ruin::Delta.packet()),
                                code: code.clone(),
                                host_addr: src,
                                config,
                                humans: vec![HumanMember {
                                    valley_v2: valley.remove(&src).is_some_and(|t| t.elapsed().as_secs()<15),
                                    addr: src,
                                    slot: 0,
                                    name: name.clone(),
                                    skin,
                                    team: 0,
                                    ready: true,
                                    last_seen: now,
                                    ping_ms: 0,
                                    spectator: false,
                                    observe: (0, None),
                                    inventory_seq: 0,
                                    last_input_seq: 0,
                                    motion: Default::default(),
                                    pending_jump: 0,
                                    input_time: now,
                                    last_ack_event_id: 0,
                                }],
                                bots: Vec::new(),
                                running: None,
                            };
                            // Default-add 2 friendly bots so even 1-2 friends can test immediately!
                            let initial_slots = 2usize;
                            #[cfg(test)]
                            let initial_slots = if probe_stop.is_some() || local.as_ref().is_some_and(|l| l.empty_lobby) {
                                0
                            } else {
                                initial_slots
                            };
                            for bi in 0..initial_slots {
                                if room.config.survival {
                                    continue;
                                }
                                if let Some(slot) = room.first_free_slot() {
                                    let preset = ((bi + 1) % crate::net::protocol::bot_preset_count()) as u8;
                                    room.bots.push(BotMember {
                                        slot,
                                        bot_preset: preset,
                                        team: (slot as u8) % 4,
                                    });
                                }
                            }
                            println!("[room {code}] created by {name} ({src})");
                            addr_to_room.insert(src, code.clone());
                            broadcast_lobby(&socket, &room);
                            rooms.insert(code, room);
                        }
                        ClientPacket::JoinRoom {
                            spectate,
                            code,
                            nickname,
                            skin,
                        } => {
                            let clean_code = sanitize_room_code(&code);
                            if let Some(old_code) = addr_to_room.remove(&src) {
                                remove_human_from_room(&socket, &mut rooms, &old_code, src);
                            }
                            let Some(room) = rooms.get_mut(&clean_code) else {
                                send_pkt(
                                    &socket,
                                    src,
                                    &ServerPacket::Error(format!("房间 {clean_code} 不存在")),
                                );
                                continue;
                            };
                            if room.custom_map.as_ref().is_some_and(|m|m.side==384) && !valley.get(&src).is_some_and(|t|t.elapsed().as_secs()<15) {
                                send_pkt(&socket,src,&ServerPacket::Error("雾汀河谷需要新版客户端，请更新或重试".into()));continue;
                            }
                            if room.running.is_some() && !spectate {
                                send_pkt(
                                    &socket,
                                    src,
                                    &ServerPacket::Error("该房间已开局，请等待本局结束".into()),
                                );
                                continue;
                            }
                            if room.humans.len() >= MAX_HUMAN_PLAYERS_PER_ROOM {
                                send_pkt(
                                    &socket,
                                    src,
                                    &ServerPacket::Error("房间真人席位已满 (最多16人)".into()),
                                );
                                continue;
                            }
                            let Some(slot) = room.first_free_slot() else {
                                send_pkt(&socket, src, &ServerPacket::Error("房间已满".into()));
                                continue;
                            };
                            let name = if local.is_some() && nickname=="Guest" { format!("Guest{}", slot + 1) } else { sanitize_nickname(&nickname) };
                            let team = (room.humans.len() as u8) % 4;
                            room.humans.push(HumanMember {
                                valley_v2: valley.remove(&src).is_some_and(|t| t.elapsed().as_secs()<15),
                                addr: src,
                                slot,
                                name: name.clone(),
                                skin,
                                team,
                                ready: false,
                                last_seen: now,
                                ping_ms: 0,
                                spectator: spectate,
                                observe: (0, None),
                                inventory_seq: 0,
                                last_input_seq: 0,
                                motion: Default::default(),
                                pending_jump: 0,
                                input_time: now,
                                last_ack_event_id: 0,
                            });
                            addr_to_room.insert(src, clean_code.clone());
                            println!("[room {clean_code}] {name} ({src}) joined slot {slot}");
                            broadcast_lobby(&socket, room);
                            if let Some(rm) = &mut room.running
                                && let Some((_, template)) = rm.starts.first()
                            {
                                let mut init = template.clone();
                                init.local_slot = slot as u8;
                                init.spectator = true;
                                rm.starts.push((src, init.clone()));
                                send_pkt(&socket, src, &ServerPacket::MatchStart(init));
                            }
                        }
                        ClientPacket::LeaveRoom => {
                            if let Some(old_code) = addr_to_room.remove(&src) {
                                remove_human_from_room(&socket, &mut rooms, &old_code, src);
                            }
                        }
                        ClientPacket::UpdatePlayer { skin, team, ready } => {
                            if let Some(code) = addr_to_room.get(&src)
                                && let Some(room) = rooms.get_mut(code)
                                && room.running.is_none()
                            {
                                if let Some(h) = room.humans.iter_mut().find(|h| h.addr == src) {
                                    h.skin = skin;
                                    if let Some(t) = team {
                                        h.team = t % 8;
                                    }
                                    h.ready = ready;
                                }
                                broadcast_lobby(&socket, room);
                            }
                        }
                        ClientPacket::Spectate(value) => {
                            if let Some(room) =
                                addr_to_room.get(&src).and_then(|code| rooms.get_mut(code))
                                && room.running.is_none()
                                && let Some(h) = room.humans.iter_mut().find(|h| h.addr == src)
                            {
                                h.spectator = value;
                                broadcast_lobby(&socket, room);
                            }
                        }
                        ClientPacket::HostSetCustomMap(map) => {
                            if map.side==193 {send_pkt(&socket,src,&ServerPacket::Error("河谷旧版地形已停用，请更新客户端".into())); continue;}
                            if let Some(room) =
                                addr_to_room.get(&src).and_then(|code| rooms.get_mut(code))
                                && room.host_addr == src
                                && room.running.is_none()
                                && map.decode().is_some()
                            {
                                if room.config.is_training() || (room.config.is_survival() && (map.side!=384 || map.deployment.is_some()))
                                    || map.deployment.as_ref().is_some_and(|d| d.config.survival)
                                {
                                    continue;
                                }
                                if map.side == 384 && room.humans.iter().any(|h| !h.valley_v2) {
                                    send_pkt(
                                        &socket,
                                        src,
                                        &ServerPacket::Error("房间成员需全部支持雾汀河谷".into()),
                                    );
                                    continue;
                                }
                                if let Some(d) = &map.deployment {
                                    room.config = d.config;
                                }
                                room.custom_map = Some(map);
                                broadcast_lobby(&socket, room);
                            }
                        }
                        ClientPacket::HostSetConfig { config } => {
                            if let Some(code) = addr_to_room.get(&src)
                                && let Some(room) = rooms.get_mut(code)
                                && room.host_addr == src
                                && room.running.is_none()
                            {
                                let was_training = room.config.is_training();
                                let was_survival = room.config.is_survival();
                                if config.seed != room.config.seed && !(was_survival && config.is_survival()) {
                                    room.custom_map = None;
                                }
                                room.config = config;
                                if config.is_training() {
                                    room.config.survival = true;
                                    room.config.control_point = true;
                                    room.config.fog_of_war = false;
                                    room.config.team_preset = 0;
                                    room.custom_map = None;
                                    room.bots.clear();
                                } else if config.is_survival() {
                                    room.config.control_point = false;
                                    if was_training {
                                        room.config.fog_of_war = true;
                                    }
                                    if !was_survival || room.custom_map.is_none() {room.custom_map = Some(crate::editor::ruins::Ruin::Delta.packet());}
                                    room.bots.clear();
                                } else {
                                    if was_training {
                                        room.config.fog_of_war = true;
                                    }
                                    let has_survival_map = room
                                        .custom_map
                                        .as_ref()
                                        .is_some_and(|m| matches!(m.side, 193 | 384));
                                    if was_survival || was_training || has_survival_map {
                                        room.custom_map = None;
                                        if was_survival || was_training {
                                            room.config.seed = room.config.seed.wrapping_add(137);
                                        }
                                    }
                                    if (was_survival || was_training)
                                        && room.humans.iter().filter(|h| !h.spectator).count() == 1
                                        && room.bots.is_empty()
                                        && let Some(slot) = room.first_free_slot()
                                    {
                                        let count = crate::net::protocol::bot_preset_count().max(1);
                                        room.bots.push(BotMember {
                                            slot,
                                            bot_preset: (1 % count) as u8,
                                            team: (slot as u8) % 4,
                                        });
                                    }
                                }
                                broadcast_lobby(&socket, room);
                            }
                        }
                        ClientPacket::HostAddBot { bot_preset, team } => {
                            if let Some(code) = addr_to_room.get(&src)
                                && let Some(room) = rooms.get_mut(code)
                                && room.host_addr == src
                                && room.running.is_none()
                            {
                                if room.config.survival {
                                    continue;
                                }
                                if let Some(slot) = room.first_free_slot() {
                                    let count = crate::net::protocol::bot_preset_count().max(1);
                                    room.bots.push(BotMember {
                                        slot,
                                        bot_preset: (usize::from(bot_preset) % count) as u8,
                                        team: team % 8,
                                    });
                                    broadcast_lobby(&socket, room);
                                }
                            }
                        }
                        ClientPacket::HostTeam{slot,team}=>{
                            if let Some(room)=addr_to_room.get(&src).and_then(|k|rooms.get_mut(k))
                            && room.host_addr==src && room.running.is_none() && !room.config.is_training() && team<8{
                                if let Some(h)=room.humans.iter_mut().find(|h|h.slot==slot as usize){h.team=team;}
                                if let Some(b)=room.bots.iter_mut().find(|b|b.slot==slot as usize){b.team=team;}
                                room.config.team_preset=3;
                                broadcast_lobby(&socket,room);
                            }
                        }
                        ClientPacket::HostRemoveSlot { slot } => {
                            if let Some(code) = addr_to_room.get(&src)
                                && let Some(room) = rooms.get_mut(code)
                                && room.host_addr == src
                                && room.running.is_none()
                            {
                                if let Some(index)=room.humans.iter().position(|h|h.slot==slot as usize && h.addr!=src){
                                    let addr=room.humans.remove(index).addr;
                                    addr_to_room.remove(&addr);
                                    send_pkt(&socket,addr,&ServerPacket::Error("已被房主移出房间".into()));
                                    broadcast_lobby(&socket,room);
                                }
                                let before = room.bots.len();
                                room.bots.retain(|b| b.slot != usize::from(slot));
                                if room.bots.len() != before {
                                    broadcast_lobby(&socket, room);
                                }
                            }
                        }
                        ClientPacket::HostStartMatch => {
                            if let Some(code) = addr_to_room.get(&src).cloned()
                                && let Some(room) = rooms.get_mut(&code)
                                && room.host_addr == src
                                && room.running.is_none()
                            {
                                if room.humans.iter().any(|h| !h.spectator && !h.ready) {
                                    send_pkt(&socket, src, &ServerPacket::Error("请等待来宾准备".into()));
                                    continue;
                                }
                                let human_count = room.humans.iter().filter(|h| !h.spectator).count();
                                let guards_present =
                                    room.custom_map.as_ref().is_some_and(|m|m.is_archipelago() || m.is_frost()) || crate::editor::combat::guards::total(&room.package.p.guards) > 0;
                                let min_ok = if room.config.is_training() {
                                    human_count >= 1
                                } else if room.config.is_survival()
                                    && (guards_present || survival_auto_backfill_enabled())
                                {
                                    human_count >= 1
                                } else {
                                    human_count + room.bots.len() >= 2
                                };
                                if !min_ok {
                                    send_pkt(
                                        &socket,
                                        src,
                                        &ServerPacket::Error(
                                            if room.config.is_training() {
                                                "至少需要 1 名玩家才能进入训练基地".into()
                                            } else {
                                                "至少需要 2 名参战角色才能开局".into()
                                            },
                                        ),
                                    );
                                    continue;
                                }
                                if room.custom_map.as_ref().is_some_and(|map| map.spawns.len()
                                    < room.humans.iter().filter(|h| !h.spectator).count() + room.bots.len()) {
                                    send_pkt(&socket, src, &ServerPacket::Error("地图出生点不足，请增加出生点或减少参战者".into()));
                                    continue;
                                }
                                let p = room.package.p.clone();
                                if !room.config.is_control_point()
                                    && !room.config.is_training()
                                    && !(room.config.is_survival()
                                        && survival_auto_backfill_enabled())
                                    && team_preset_from_u8(room.config.team_preset) == crate::editor::TeamPreset::Custom
                                    && let Some(map) = &room.custom_map
                                    && map.decode().is_some_and(|(b,_)| crate::editor::ruins::Ruin::identify(&b).is_some())
                                {
                                    let max_team = (room.humans.iter().filter(|h| !h.spectator).count() + room.bots.len() - 1) as u8;
                                    let mut teams = room.humans.iter().filter(|h| !h.spectator).map(|h| h.team)
                                        .chain(room.bots.iter().map(|b| b.team)).enumerate()
                                        .map(|(i,t)| map.deployment.as_ref().map_or(t, |d| d.positions[i].2).min(max_team));
                                    if teams.next().is_some_and(|first| teams.all(|t| t == first)) {
                                        send_pkt(&socket, src, &ServerPacket::Error("请分配至少两支队伍".into()));
                                        continue;
                                    }
                                }
                                let inits = room.start_match(&p.tuning, &p.weapons);
                                let bot_total = inits.first().map_or(room.bots.len(), |(_, init)| {
                                    init.slots.iter().filter(|m| !m.is_human).count()
                                });
                                println!(
                                    "[room {code}] match started ({} humans + {} bots, seed={})",
                                    room.humans.len(),
                                    bot_total,
                                    room.config.seed
                                );
                                for (addr, init) in inits {
                                    send_pkt(&socket, addr, &ServerPacket::MatchStart(init));
                                }
                            }
                        }
                        ClientPacket::HostReturnLobby => {
                            if let Some(code) = addr_to_room.get(&src).cloned()
                                && let Some(room) = rooms.get_mut(&code)
                                && room.host_addr == src
                                && room.running.is_some()
                            {
                                room.running = None;
                                // Rotate generated arenas only. A custom deployment's seed
                                // also determines its objectives and must survive a rematch.
                                if room.custom_map.is_none() {
                                    room.config.seed = room.config.seed.wrapping_add(137);
                                }
                                for h in &mut room.humans {
                                    h.ready = h.addr == room.host_addr;
                                }
                                for h in &room.humans {
                                    let snap = room.lobby_snapshot_for(h.addr);
                                    send_pkt(&socket, h.addr, &ServerPacket::ReturnedToLobby(snap));
                                }
                                println!("[room {code}] returned to lobby");
                            }
                        }
                        ClientPacket::InventoryAction {
                            match_id,
                            seq,
                            action,
                        } => {
                            if let Some(room) =
                                addr_to_room.get(&src).and_then(|code| rooms.get_mut(code))
                                && let Some(h) = room.humans.iter_mut().find(|h| h.addr == src)
                                && let Some(rm) = room.running.as_mut()
                                && !rm.ended
                                && match_id == rm.match_id
                                && !h.spectator
                                && seq > h.inventory_seq
                            {
                                h.inventory_seq = seq;
                                if !rm.battle.airborne(h.slot) { rm.battle.0.slot_inventory(h.slot, Some(action)); }
                            }
                        }
                        ClientPacket::Input(mut ni) => {
                            if ![
                                ni.aim_x,
                                ni.aim_y,
                                ni.throw_tx,
                                ni.throw_ty,
                                ni.ping_x,
                                ni.ping_y,
                            ]
                            .into_iter()
                            .all(|v| v.is_finite() && v.abs() < 100000.)
                            {
                                continue;
                            }
                            if let Some(code) = addr_to_room.get(&src)
                                && let Some(room) = rooms.get_mut(code)
                            {
                                if room.running.as_ref().is_none_or(|rm| rm.match_id != ni.match_id) {
                                    continue;
                                }
                                let mut human_slot = None;
                                if let Some(h) = room.humans.iter_mut().find(|h| h.addr == src) {
                                    if !h.spectator && ni.seq > h.last_input_seq {
                                        ni.filter_edges(h.last_input_seq);
                                        h.motion.ack_tick =
                                            room.running.as_ref().map_or(0, |rm| rm.tick + 1);
                                        if ni.flags & crate::net::protocol::INPUT_BLOCKED != 0 {
                                            h.pending_jump = 0;
                                        } else if ni.flags & INPUT_JUMP != 0 {
                                            h.pending_jump = ni.jump_seq;
                                        }
                                        h.last_input_seq = ni.seq;
                                        h.input_time = now;
                                        human_slot = Some(h.slot);
                                    }
                                    if ni.ack_event_id > h.last_ack_event_id {
                                        h.last_ack_event_id = ni.ack_event_id;
                                    }
                                }
                                if let (Some(slot), Some(rm)) = (human_slot, room.running.as_mut())
                                    && !rm.ended
                                    && rm.battle.fighters[slot].as_ref().is_some_and(|f| f.hp > 0.)
                                {
                                    rm.battle.marks[slot] =
                                        ni.waypoint.map(Vec2::from_array).filter(|p| {
                                            p.is_finite()
                                                && p.min_element() >= 0.
                                                && p.max_element() < rm.battle.board.size()
                                        });
                                    if ni.flags & crate::net::protocol::INPUT_BLOCKED != 0 {
                                        rm.battle.human_inputs[slot] = None;
                                        rm.battle.set_slot_pointer(slot, None);
                                        rm.battle.fighters[slot].as_mut().unwrap().cancel_trigger();
                                        continue;
                                    }
                                    if rm.battle.airborne(slot) {
                                        let a=net_input_to_seat(ni);
                                        rm.battle.set_slot_input(slot,BotInput{movement:a.movement,aim:a.aim,run:a.run,jump:a.jump,..Default::default()});
                                        continue;
                                    }
                                    if ni.flags & INPUT_CYCLE_MODE != 0 {
                                        rm.battle.cycle_slot_fire_mode(slot);
                                    }
                                    if ni.flags & INPUT_DROP_SPARE != 0 {
                                        rm.battle.drop_slot_spare_weapon(slot);
                                    }
                                    let mut input = net_input_to_seat(ni);
                                    if input.interact {
                                        rm.battle.0.slot_inventory(slot, None);
                                        input.interact = false;
                                    }
                                    rm.battle.set_slot_input(slot, input);
                                    rm.battle.set_slot_pointer(slot, ni.pointer());
                                }
                            }
                        }
                        ClientPacket::Observe { match_id, seq, target } => {
                            if let Some(room) = addr_to_room.get(&src).and_then(|code| rooms.get_mut(code))
                                && let Some(h) = room.humans.iter_mut().find(|h| h.addr == src)
                                && let Some(rm) = room.running.as_ref()
                                && !rm.ended && rm.match_id == match_id && seq > h.observe.0
                                && rm.battle.rules.battle().elimination && rm.battle.prep_timer <= 0.
                                && (h.spectator || rm.battle.fighters[h.slot].as_ref().is_some_and(|f| !f.alive()))
                                && (h.spectator || !rm.battle.follow_squad_only(h.slot)
                                    || target.is_none_or(|s| rm.battle.same_team(h.slot, usize::from(s))))
                                && target.is_none_or(|slot| rm.battle.fighters.get(usize::from(slot))
                                    .and_then(Option::as_ref).is_some_and(|f| f.alive()))
                            {
                                h.observe = (seq, target);
                            }
                        }
                        ClientPacket::Deploy {
                            match_id,
                            seq,
                            point,
                            ready,
                        } => {
                            if let Some(room) =
                                addr_to_room.get(&src).and_then(|code| rooms.get_mut(code))
                                && let Some(h) =
                                    room.humans.iter().find(|h| h.addr == src && !h.spectator)
                                && let Some(rm) = room.running.as_mut()
                                && rm.match_id == match_id
                                && rm.battle.rules.battle().elimination
                                && rm.battle.prep_timer > 0.
                                && seq > rm.deploy_seq[h.slot]
                            {
                                rm.deploy_seq[h.slot] = seq;
                                if rm.battle.set_slot_spawn_choice(
                                    h.slot,
                                    crate::editor::combat::SpawnChoice::Point(point as usize),
                                ) && ready
                                {
                                    rm.battle.request_slot_respawn(h.slot);
                                }
                            }
                        }
                        ClientPacket::PrepAction(act) => {
                            if let Some(code) = addr_to_room.get(&src)
                                && let Some(room) = rooms.get_mut(code)
                            {
                                let slot = room
                                    .humans
                                    .iter()
                                    .find(|h| h.addr == src)
                                    .map(|h| h.slot);
                                if let (Some(slot), Some(rm)) = (slot, room.running.as_mut()) {
                                    if rm.ended
                                        || rm.battle.rules.battle().elimination
                                        || rm.battle.fighters[slot].is_none()
                                    {
                                        continue;
                                    }
                                    if rm.battle.rules.play_mode == PlayMode::ControlPoint
                                        && matches!(
                                            act,
                                            NetPrepAction::SelectWeapon(_)
                                                | NetPrepAction::SelectThrowable(_)
                                        )
                                    {
                                        continue;
                                    }
                                    match act {
                                        NetPrepAction::BuyShopItem(item) => {
                                            use crate::editor::combat::{
                                                ShopItem, skirmish_weapons,
                                            };
                                            if matches!(item,ShopItem::Weapon(w) if !skirmish_weapons().contains(&w))
                                                || matches!(item, ShopItem::Armor(ArmorLevel::None))
                                            {
                                                continue;
                                            }
                                            rm.battle.buy_shop_item(slot, item);
                                        }
                                        NetPrepAction::SelectWeapon(w) => {
                                            if !crate::editor::combat::skirmish_weapons()
                                                .contains(&weapon_from_u8(w))
                                            {
                                                continue;
                                            }
                                            let _ = rm
                                                .battle
                                                .set_slot_respawn_weapon(slot, weapon_from_u8(w));
                                        }
                                        NetPrepAction::SelectThrowable(g) => {
                                            rm.battle.set_slot_respawn_throwable(
                                                slot,
                                                grenade_from_u8(g),
                                            );
                                        }
                                        NetPrepAction::SelectSpawn(choice) => {
                                            let _ = rm
                                                .battle
                                                .set_slot_spawn_choice(slot, choice.to_engine());
                                        }
                                        NetPrepAction::RequestDeploy => {
                                            let _ = rm.battle.request_slot_respawn(slot);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }

        // 2. Fixed-timestep simulation ticks (60Hz)
        let now = Instant::now();
        let mut steps = 0;
        while now >= next_tick && steps < 4 {
            next_tick += tick_dur;
            steps += 1;

            for room in rooms.values_mut() {
                let _scope = crate::profile::enter(Some(room.package.p.clone()));
                let Some(rm) = room.running.as_mut() else {
                    continue;
                };
                rm.tick = rm.tick.wrapping_add(1);

                if !rm.ended {
                    for h in &room.humans {
                        if h.input_time.elapsed() > Duration::from_millis(350) {
                            rm.battle.human_inputs[h.slot] = None;
                            rm.battle.set_slot_pointer(h.slot, None);
                        }
                    }
                    if room.config.is_training() {
                        for &(slot_idx, _, _) in &rm.training_dummy_slots {
                            rm.battle.human_inputs[slot_idx] = Some(BotInput::default());
                        }
                        rm.training_restore_flash = (rm.training_restore_flash - TICK_DT).max(0.0);
                    }
                    // Input and inventory actions can emit cues between simulation ticks.
                    let mut cues = std::mem::take(&mut rm.battle.cues);
                    rm.recent_sounds.append(&mut rm.battle.sound_events);
                    let start=profile_ticks.then(Instant::now);
                    rm.battle
                        .0
                        .advance_frame(TICK_DT, Default::default(), |_| {});
                    #[cfg(test)]
                    rm.battle.test_airdrop();
                    if let Some(start)=start && rm.battle.prep_timer<=0. {
                        samples.push(start.elapsed().as_micros());
                        if samples.len()==60 {
                            eprintln!("tick_us={samples:?}");
                            samples.sort_unstable();
                            eprintln!("simulation n=60 tick={} avg_us={} p95_us={} max_us={}",rm.tick,samples.iter().sum::<u128>()/60,samples[56],samples[59]);
                            samples.clear();
                        }
                    }
                    // Preserve the original visibility mask, even for late endpoints.
                    rm.paths.retain(|(p, _)| p.in_history(rm.tick));
                    for mut path in rm.battle.paths.iter().copied() {
                        path.tick = rm.tick;
                        let mut mask = 0u64;
                        for viewer in &room.humans {
                            if !room.config.fog_of_war
                                || viewer.spectator
                                || (rm.battle.rules.battle().elimination
                                    && rm.battle.fighters[viewer.slot]
                                        .as_ref()
                                        .is_some_and(|f| f.hp <= 0.))
                                || (fighter_visible_to_team(
                                    &rm.battle,
                                    viewer.slot,
                                    path.owner as usize,
                                    true,
                                ) && visible_point(
                                    &rm.battle,
                                    viewer.slot,
                                    vec2(path.x0, path.y0),
                                ) && visible_point(
                                    &rm.battle,
                                    viewer.slot,
                                    vec2(path.x1, path.y1),
                                ))
                            {
                                mask |= 1u64 << viewer.slot;
                            }
                        }
                        rm.paths.push_back((path, mask));
                    }
                    rm.battle.paths.clear();
                    for h in &mut room.humans {
                        let edge = std::mem::take(&mut h.pending_jump);
                        if rm.battle.fighters[h.slot].as_ref().is_none_or(|f| f.hp <= 0. || f.lift() <= 0.) {
                            h.motion.jump_seq = 0;
                            h.motion.jump_tick = 0;
                        }
                        if edge != 0 && rm.battle.cues.iter().any(|(slot, cue)| {
                            *slot == h.slot && matches!(cue, WeaponCue::Action(SoundCue::Jump))
                        }) {
                            h.motion.jump_seq = edge;
                            h.motion.jump_tick = rm.tick;
                        }
                    }
                    rm.recent_sounds.extend(rm.battle.sound_events.drain(..));

                    // Collect authoritative events into reliable ring buffer
                    cues.append(&mut rm.battle.cues);
                    for (slot, cue) in cues {
                        let Some(f) = rm.battle.fighters[slot].as_ref() else {
                            continue;
                        };
                        let pos = f.pos;
                        let weapon = weapon_to_u8(f.slot.weapon);
                        match cue {
                            WeaponCue::Gun(CarbineSound::Shot)
                            | WeaponCue::Action(SoundCue::ShotgunBlast | SoundCue::CrossbowFire) => {
                                rm.shot_count[slot] += 1;
                                if let Some(h) = room.humans.iter_mut().find(|h| h.slot == slot) {
                                    h.motion.last_shot_tick = rm.tick;
                                }
                                rm.push_event(NetEventKind::Shot {
                                    tick: rm.tick,
                                    shot_id: rm.shot_count[slot],
                                    slot: slot as u8,
                                    weapon,
                                    x: pos.x,
                                    y: pos.y,
                                });
                            }
                            WeaponCue::Action(SoundCue::GrenadeThrow) => {
                                rm.push_event(NetEventKind::GrenadeThrow {
                                    slot: slot as u8,
                                    x: pos.x,
                                    y: pos.y,
                                });
                            }
                            other => {
                                if let Some(cue) =
                                    crate::net::protocol::MechanicalCue::encode(other)
                                {
                                    let weapon = f.slot.weapon;
                                    rm.push_event(NetEventKind::Mechanical {
                                        tick: rm.tick,
                                        slot: slot as u8,
                                        weapon,
                                        at: pos.to_array(),
                                        cue,
                                    });
                                }
                            }
                        }
                    }

                    // A close-range hit can resolve on the firing tick. Emit shot before damage and kill.
                    let destroyed: Vec<_> = rm.battle.destroyed_tiles.drain(..).collect();
                    for tile in destroyed {
                        rm.push_event(NetEventKind::TileDestroyed {
                            x: tile.x as i16,
                            y: tile.y as i16,
                        });
                    }

                    let impacts: Vec<_> = rm.battle.impacts.drain(..).collect();
                    for (att, tgt, units) in impacts {
                        rm.push_event(NetEventKind::Damage {
                            attacker: att as u8,
                            target: tgt as u8,
                            units,
                        });
                    }

                    let world_cues: Vec<_> = rm.battle.world_cues.drain(..).collect();
                    for wc in world_cues {
                        match wc {
                            SoundCue::FragExplode { pos } => {
                                rm.push_event(NetEventKind::FragExplode { x: pos.x, y: pos.y });
                            }
                            SoundCue::SmokeDeploy { pos } => {
                                rm.push_event(NetEventKind::SmokeDeploy { x: pos.x, y: pos.y });
                            }
                            SoundCue::FireIgnite { pos } => {
                                rm.push_event(NetEventKind::FireIgnite { x: pos.x, y: pos.y });
                            }
                            SoundCue::SpearDrop { pos } | SoundCue::SpearWallHit { pos } => {
                                rm.push_event(NetEventKind::ThrowImpact {
                                    at: pos.to_array(), wall: matches!(wc, SoundCue::SpearWallHit { .. })
                                });
                            }
                            SoundCue::GrenadeBounce { pos } => {
                                rm.push_event(NetEventKind::GrenadeBounce { x: pos.x, y: pos.y });
                            }
                            _ => {}
                        }
                    }

                    let total_kills: usize = rm
                        .battle
                        .stats
                        .iter()
                        .map(|s| {
                            usize::from(if rm.battle.rules.battle().elimination {
                                s.deaths
                            } else {
                                s.eliminations
                            })
                        })
                        .sum();
                    if total_kills > rm.prev_kill_count {
                        let new_n = (total_kills - rm.prev_kill_count).min(rm.battle.kill_feed.len());
                        let start = rm.battle.kill_feed.len().saturating_sub(new_n);
                        let new_kills: Vec<_> = rm.battle.kill_feed[start..].to_vec();
                        for ke in new_kills {
                            let (tag, sub) = kill_cause_to_u8(ke.cause);
                            rm.push_event(NetEventKind::Kill {
                                killer: if ke.cause.environmental() { u8::MAX } else { ke.killer as u8 },
                                victim: ke.victim as u8,
                                cause_tag: tag,
                                cause_sub: sub,
                                time: ke.time,
                            });
                        }
                        rm.prev_kill_count = total_kills;
                    }

                    if room.config.is_training() {
                        // Fast respawn for passive range dummies (Room 1) & sparring bots (Room 3)
                        for &(slot_idx, tile, armor_lv) in &rm.training_dummy_slots {
                            if let Some(f) = rm.battle.fighters[slot_idx].as_mut() {
                                if f.hp <= 0.0 {
                                    rm.training_respawn_timers[slot_idx] += TICK_DT;
                                    if rm.training_respawn_timers[slot_idx] >= 1.5 {
                                        rm.training_respawn_timers[slot_idx] = 0.0;
                                        f.hp = crate::editor::combat::max_hp();
                                        f.armor = crate::armor::ArmorState::from_level(armor_lv);
                                        f.pos = crate::editor::board::center(tile);
                                        f.respawn_timer = 0.0;
                                        f.invuln_timer = 0.0;
                                        f.burn = Default::default();
                                    }
                                } else {
                                    rm.training_respawn_timers[slot_idx] = 0.0;
                                }
                            }
                        }
                        for &(slot_idx, tile) in &rm.training_sparring_slots {
                            if let Some(f) = rm.battle.fighters[slot_idx].as_mut() {
                                if f.hp <= 0.0 {
                                    rm.training_respawn_timers[slot_idx] += TICK_DT;
                                    if rm.training_respawn_timers[slot_idx] >= 1.8 {
                                        rm.training_respawn_timers[slot_idx] = 0.0;
                                        f.hp = crate::editor::combat::max_hp();
                                        f.armor = crate::armor::ArmorState::from_level(ArmorLevel::Lv1);
                                        f.pos = crate::editor::board::center(tile);
                                        f.respawn_timer = 0.0;
                                        f.invuln_timer = 0.0;
                                        f.burn = Default::default();
                                    }
                                } else {
                                    rm.training_respawn_timers[slot_idx] = 0.0;
                                }
                            }
                        }
                        // Replenish Armory ground loot racks every 2.0s
                        rm.training_replenish_timer += TICK_DT;
                        if rm.training_replenish_timer >= 2.0 {
                            rm.training_replenish_timer = 0.0;
                            let mut to_spawn = Vec::new();
                            for &(pos, item) in &rm.training_racks {
                                if !rm.battle.drops.iter().any(|d| d.pos.distance(pos) < 6.0) {
                                    to_spawn.push((pos, item));
                                }
                            }
                            for (pos, item) in to_spawn {
                                rm.battle.drops.push(crate::editor::combat::GroundDrop {
                                    death: None,
                                    landing: None,
                                    id: rm.training_next_drop_id,
                                    origin: pos,
                                    pos,
                                    item,
                                    ttl: f32::MAX,
                                    age: 0.0,
                                });
                                rm.training_next_drop_id = rm.training_next_drop_id.wrapping_add(1);
                            }
                        }
                        // Restore destroyed Room 4 wood cover every 15.0s
                        rm.training_restore_timer += TICK_DT;
                        if rm.training_restore_timer >= 15.0 {
                            rm.training_restore_timer = 0.0;
                            let mut restored_any = false;
                            let stride = crate::editor::board::SIDE;
                            for &(tile, kind) in &rm.training_wood_cells {
                                if rm.battle.board.cell_kind(tile) != kind {
                                    rm.battle.board.set_cell(tile, kind);
                                    if tile.y >= 0 && tile.x >= 0 {
                                        let idx = tile.y as usize * stride + tile.x as usize;
                                        if idx < rm.battle.obstacle_hp.len() {
                                            rm.battle.obstacle_hp[idx] = kind.max_hp();
                                        }
                                    }
                                    restored_any = true;
                                }
                            }
                            if restored_any {
                                rm.battle.board_version = rm.battle.board_version.wrapping_add(1);
                                rm.training_restore_flash = 1.5;
                            }
                        }
                    }

                    if !room.config.is_training() && rm.battle.is_finished() {
                        rm.ended = true;
                        println!(
                            "[room {}] match finished, winner team={:?}",
                            room.code,
                            rm.battle.winning_team()
                        );
                    }
                }

                // Broadcast snapshots at 30 Hz
                let fog_on = room.config.fog_of_war;
                if rm.tick.is_multiple_of(SNAPSHOT_EVERY_TICKS) {
                    for h in &room.humans {
                        let snap = build_snapshot_for_human(h.addr == room.host_addr, fog_on, rm, h);
                        send_pkt(&socket, h.addr, &ServerPacket::Snapshot(snap));
                    }
                    rm.recent_sounds.clear();
                }
            }
        }
        if steps == 4 {
            next_tick = Instant::now() + tick_dur;
        }

        // 3. Periodic disconnect cleanup (every 2s)
        if last_cleanup.elapsed().as_secs_f32() >= 2.0 {
            last_cleanup = Instant::now();
            let mut stale: Vec<(String, SocketAddr)> = Vec::new();
            for (code, room) in &rooms {
                for h in &room.humans {
                    if h.last_seen.elapsed().as_secs_f32() > CLIENT_TIMEOUT_SECS {
                        stale.push((code.clone(), h.addr));
                    }
                }
            }
            for (code, addr) in stale {
                if local.as_ref().is_some_and(|lan| lan.owner == addr) {
                    close_lan(&socket, &addr_to_room);
                    return;
                }
                addr_to_room.remove(&addr);
                remove_human_from_room(&socket, &mut rooms, &code, addr);
            }
        }

        // Sleep briefly to keep server CPU usage super low (<1% idle!)
        let sleep_for = next_tick
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(2));
        if !sleep_for.is_zero() {
            std::thread::sleep(sleep_for);
        }
    }
}

fn remove_human_from_room(
    socket: &UdpSocket,
    rooms: &mut HashMap<String, Room>,
    code: &str,
    addr: SocketAddr,
) {
    let mut should_remove_room = false;
    if let Some(room) = rooms.get_mut(code) {
        if let Some(pos) = room.humans.iter().position(|h| h.addr == addr) {
            let removed = room.humans.remove(pos);
            if let Some(rm) = &mut room.running {
                rm.starts.retain(|(a, _)| *a != addr);
                rm.battle.human_inputs[removed.slot] = None;
                if rm.battle.rules.battle().elimination && !rm.ended && !removed.spectator {
                    rm.battle.forfeit(removed.slot);
                    if rm.battle.prep_timer > 0. {
                        rm.battle.fighters[removed.slot] = None;
                    }
                } else if !rm.battle.rules.battle().elimination {
                    rm.battle.fighters[removed.slot] = None;
                }
            }
            println!("[room {code}] {} ({addr}) left", removed.name);
        }
        if room.humans.is_empty() {
            should_remove_room = true;
        } else {
            if room.host_addr == addr {
                room.host_addr = room.humans[0].addr;
                println!(
                    "[room {code}] host promoted to {}",
                    room.humans[0].name
                );
            }
            broadcast_lobby(socket, room);
        }
    }
    if should_remove_room {
        rooms.remove(code);
        println!("[room {code}] closed (empty)");
    }
}

fn close_lan(socket: &UdpSocket, players: &HashMap<SocketAddr, String>) {
    let closed = ServerPacket::Error(crate::net::lan::CLOSED.into());
    for addr in players.keys() {
        for _ in 0..3 { send_pkt(socket, *addr, &closed); }
    }
}

#[test]
fn airlift_version_rejection_udp() {
    use crate::net::protocol::{PROTOCOL_MAGIC, PROTOCOL_VERSION, WirePacket};
    let server = UdpSocket::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let client = UdpSocket::bind("127.0.0.1:0").unwrap();
    client.connect(server.local_addr().unwrap()).unwrap();
    client.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
    let (tx,rx) = std::sync::mpsc::channel();
    let worker = std::thread::Builder::new().stack_size(32 << 20)
        .spawn(move || serve_loop(server, None, Some(rx))).unwrap();
    let mut buf = [0; 1500];
    for version in 23..PROTOCOL_VERSION {
        let request = WirePacket {
            magic: PROTOCOL_MAGIC,
            version,
            payload: ClientPacket::JoinRoom {
                spectate: false, code: "TEST".into(), nickname: "legacy".into(), skin: 0,
            },
        };
        let raw = bincode::serialize(&request).unwrap();
        client.send(&raw).unwrap();
        let n = client.recv(&mut buf).unwrap();
        assert!(n <= raw.len());
        let reply: WirePacket<ServerPacket> = bincode::deserialize(&buf[..n]).unwrap();
        assert_eq!((reply.magic,reply.version),(PROTOCOL_MAGIC,version));
        assert!(matches!(reply.payload,ServerPacket::Error(msg) if msg==format!("v{PROTOCOL_VERSION}")));
    }
    client.send(&encode_packet(&ClientPacket::Ping { client_time_ms: 51 }).unwrap()).unwrap();
    let n = client.recv(&mut buf).unwrap();
    assert!(matches!(decode_packet::<ServerPacket>(&buf[..n]),Some(ServerPacket::Pong {client_time_ms:51})));
    tx.send(()).unwrap();
    worker.join().unwrap();
}

#[test]
fn airlift_private_snapshot() {
    use crate::{arena::Map,editor::combat::survival};
    let Map::Skirmish(mut setup)=survival::solo() else { unreachable!() };
    setup.slots[1]=setup.slots[0];
    setup.slots[2]=setup.slots[0];
    let mut world=Box::new(crate::game::Game::for_map(Map::Skirmish(setup)));
    let b=world.battle.as_mut().unwrap();
    b.rules.teams[..3].copy_from_slice(&[0,0,1]);
    b.begin_airlift();
    b.marks[1]=Some(vec2(112.,160.));
    b.marks[2]=Some(vec2(208.,240.));
    let mut rm=RunningMatch {
        deploy_seq:[0;MAX_SLOTS],match_id:1,starts:vec![],paths:VecDeque::new(),
        shot_count:[0;MAX_SLOTS],battle:MatchWorld(world),tick:1,next_event_id:0,
        event_ring:VecDeque::new(),recent_sounds:vec![],prev_kill_count:0,ended:false,
        training_racks:Vec::new(),training_wood_cells:Vec::new(),
        training_replenish_timer:0.0,training_restore_timer:0.0,training_restore_flash:0.0,
        training_next_drop_id:100_000,training_dummy_slots:Vec::new(),
        training_sparring_slots:Vec::new(),training_respawn_timers:[0.0;MAX_SLOTS],
    };
    let h=HumanMember{
        valley_v2:true,spectator:false,addr:"127.0.0.1:1".parse().unwrap(),slot:0,
        name:String::new(),skin:0,team:0,ready:true,last_seen:Instant::now(),ping_ms:0,
        observe:(0,None),inventory_seq:0,last_input_seq:0,motion:Default::default(),
        pending_jump:0,input_time:Instant::now(),last_ack_event_id:0
    };
    for fog in [true,false] {
        let s=build_snapshot_for_human(true,fog,&rm,&h);
        assert_eq!(s.waypoints,vec![(1,[112.,160.])]);
        assert_eq!(s.transport.unwrap().crew.iter().map(|a|a.slot).collect::<Vec<_>>(),vec![0,1]);
        assert!(s.guard_positions.is_empty() && s.drops.is_empty());
        assert!(s.fighters.iter().all(|f|f.slot<2));
    }
    // A moving launch, a nearby report, and the reliable impact stream
    // must not identify action on the ground to a pilot. Fog on/off must
    // agree until touchdown. This uses a synthetic acoustic source.
    let p=rm.battle.fighters[0].as_ref().unwrap().pos;
    let mut fleet=survival::fleet::fresh();
    let launch=fleet.iter_mut().find(|v|v.line.is_none()).unwrap();
    launch.xy=p.to_array();
    launch.seats[0]=Some(2);
    rm.battle.survival.as_mut().unwrap().boats=fleet;
    rm.recent_sounds.push(crate::sound_print::SoundEvent::new(Some(2),p,crate::sound_print::SoundKind::Gunshot));
    rm.push_event(NetEventKind::FragExplode{x:p.x,y:p.y});
    rm.push_event(NetEventKind::Kill{killer:2,victim:3,cause_tag:0,cause_sub:0,time:1.});
    for fog in [true,false] {
        let s=build_snapshot_for_human(false,fog,&rm,&h);
        println!("air fog={fog} shots={} launch={} events={:?}",s.sound_events.len(),s.boats.iter().filter(|v|v.line.is_none()).count(),s.events);
        assert!(s.sound_events.is_empty());
        assert_eq!(s.boats.len(),8);
        assert!(s.boats.iter().all(|v| v.line.is_some()));
        assert!(matches!(s.events.as_slice(),[
            NetEvent{id:1,kind:NetEventKind::Hidden},
            NetEvent{id:2,kind:NetEventKind::Kill{..}}]));
    }
    assert_eq!(rm.event_ring[0].1&1,0,"lost ACK must not reveal ground action on landing");
    let mut watch=h.clone();
    watch.spectator=true;
    watch.slot=3;
    let s=build_snapshot_for_human(false,true,&rm,&watch);
    assert_eq!(s.boats.len(),23);
    assert!(matches!(s.events[0].kind,NetEventKind::FragExplode{..}));
    rm.battle.forfeit(0);
    let mut h = h;
    h.observe = (1, Some(2));
    for fog in [true, false] {
        let s = build_snapshot_for_human(true, fog, &rm, &h);
        assert_eq!(s.observing, Some(1));
        assert_eq!(s.waypoints, vec![(1, [112., 160.])]);
        assert_eq!(s.transport.unwrap().crew.iter().map(|a| a.slot).collect::<Vec<_>>(), vec![1]);
        assert!(s.guard_positions.is_empty() && s.drops.is_empty());
        assert!(s.fighters.iter().all(|f| f.slot < 2));
    }
    rm.battle.forfeit(1);
    let s = build_snapshot_for_human(true, true, &rm, &h);
    assert_eq!(s.observing, Some(2));
    assert!(s.transport.unwrap().rider(2).is_some());
    rm.battle.forfeit(2);
    assert!(!rm.battle.airborne(2));
    assert!(rm.battle.fighters[2].as_ref().unwrap().hp<=0.);
}

#[test]
fn valley_private_warning_and_furniture_snapshot() {
    use crate::editor::{board::center,combat::{guards::FIRST,survival}};
    let mut world=Box::new(crate::game::Game::for_map(survival::solo()));
    let b=world.battle.as_mut().unwrap();
    b.survival.as_mut().unwrap().posts=crate::editor::combat::guards::defaults(&b.board,42);
    b.set_human_spawn_choice(crate::editor::combat::SpawnChoice::Point(0));
    b.request_human_respawn();
    world.update(1./60.,Default::default());
    let mut rm=RunningMatch {
        deploy_seq:[0;MAX_SLOTS],match_id:1,starts:vec![],paths:VecDeque::new(),
        shot_count:[0;MAX_SLOTS],battle:MatchWorld(world),tick:1,next_event_id:0,
        event_ring:VecDeque::new(),recent_sounds:vec![],prev_kill_count:0,ended:false,
        training_racks:Vec::new(),training_wood_cells:Vec::new(),
        training_replenish_timer:0.0,training_restore_timer:0.0,training_restore_flash:0.0,
        training_next_drop_id:100_000,training_dummy_slots:Vec::new(),
        training_sparring_slots:Vec::new(),training_respawn_timers:[0.0;MAX_SLOTS],
    };
    let h=HumanMember{
        valley_v2:true,spectator:false,addr:"127.0.0.1:1".parse().unwrap(),slot:0,
        name:String::new(),skin:0,team:0,ready:true,last_seen:Instant::now(),ping_ms:0,
        observe:(0,None),inventory_seq:0,last_input_seq:0,motion:Default::default(),
        pending_jump:0,input_time:Instant::now(),last_ack_event_id:0
    };
    let t=ivec2(30,51);
    assert_eq!(rm.battle.damage_obstacle(t,1),(true,false));
    let damaged=build_snapshot_for_human(false,true,&rm,&h);
    assert!(damaged.damaged_tiles.iter().any(|d| d.x==30 && d.y==51 && d.hp>0));
    assert_eq!(rm.battle.damage_obstacle(t,100000),(true,true));
    let me=rm.battle.fighters[0].as_mut().unwrap();
    me.pos=center(ivec2(31,45));
    let guard=rm.battle.fighters[FIRST].as_mut().unwrap();
    guard.pos=center(ivec2(31,36));
    guard.patrol.target=Some(0);
    guard.patrol.alert=3;
    guard.patrol.percent=85;
    let packet=ServerPacket::Snapshot(build_snapshot_for_human(false,true,&rm,&h));
    let bytes=encode_packet(&packet).unwrap();
    let Some(ServerPacket::Snapshot(s))=decode_packet(&bytes) else{panic!()};
    assert_eq!(s.warnings,[(0,12,85)]);
    assert!(!s.fighters.iter().any(|f|usize::from(f.slot)==FIRST));
    assert!(s.guard_positions.is_empty() && s.guard_plan.is_none());
    assert!(s.damaged_tiles.iter().any(|d|d.x==30 && d.y==51 && d.hp==0));
    assert!(!build_snapshot_for_human(true,true,&rm,&h).guard_positions.is_empty());
    assert!(rm.battle.guard_warnings(1).is_empty());
    air_loopback(&mut rm,&h);
}

#[cfg(test)]
fn air_loopback(rm: &mut RunningMatch, h: &HumanMember) {
    use crate::editor::combat::survival::DESCENT;
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    socket
        .set_read_timeout(Some(std::time::Duration::from_secs(2)))
        .unwrap();
    let snapshot = |rm: &RunningMatch| {
        let snap = build_snapshot_for_human(false, true, rm, h);
        let packet = encode_packet(&ServerPacket::Snapshot(snap.clone())).unwrap();
        use crate::net::protocol::{WorldAssembly, world_datagrams};
        let frames = world_datagrams(&packet);
        println!(
            "v{} snapshot {} bytes {} drops {} frames {} wire bytes",
            crate::net::protocol::PROTOCOL_VERSION,
            packet.len(),
            snap.drops.len(),
            frames.len(),
            frames.iter().map(Vec::len).sum::<usize>()
        );
        let mut assembly = WorldAssembly::default();
        let mut buf = [0; 1200];
        let mut complete = None;
        for frame in frames {
            assert!(frame.len() <= buf.len());
            socket
                .send_to(&frame, socket.local_addr().unwrap())
                .unwrap();
            let n = socket.recv(&mut buf).unwrap();
            complete = assembly.receive(&buf[..n]);
        }
        let Some(ServerPacket::Snapshot(decoded)) = decode_packet(&complete.unwrap()) else {
            panic!()
        };
        assert_eq!(decoded.air, snap.air);
        assert_eq!(decoded.time, snap.time);
        assert_eq!(
            bincode::serialize(&decoded.drops).unwrap(),
            bincode::serialize(&snap.drops).unwrap()
        );
        decoded
    };
    rm.battle.step_airspace();
    let first = snapshot(rm);
    assert!(first.air.flight.is_some() && first.air.crates.is_empty());
    for _ in 0..230 {
        rm.battle.time += 0.1;
        rm.battle.step_airspace();
        if !rm.battle.survival.as_ref().unwrap().air.crates.is_empty() {
            break;
        }
    }
    let airborne = snapshot(rm).air.crates[0].clone();
    let p = Vec2::from(airborne.point);
    rm.battle.fighters[0].as_mut().unwrap().pos = p;
    assert!(airborne.height(rm.battle.time) > 0.9 && !rm.battle.nearby_airdrop(p));
    assert!(
        !rm.battle
            .drops
            .iter()
            .any(|d| d.death == Some(airborne.key))
    );
    rm.battle.time = airborne.released + DESCENT + 0.01;
    rm.battle.step_airspace();
    let landed = snapshot(rm);
    assert!(landed.air.crates[0].smoke(landed.time) > 0.);
    let ids: Vec<_> = landed
        .drops
        .iter()
        .filter(|d| d.cache == Some(airborne.key))
        .map(|d| d.id)
        .collect();
    assert_eq!(ids.len(), 6);
    for (i, id) in ids.into_iter().enumerate() {
        assert!(rm.battle.take_ground_drop(id).is_some());
        assert!(rm.battle.take_ground_drop(id).is_none());
        rm.battle.step_airspace();
        assert_eq!(rm.battle.nearby_airdrop(p), i < 5);
    }
    rm.battle.time += 1.1;
    let empty = snapshot(rm);
    assert_eq!(empty.air.crates[0].smoke(empty.time), 0.);
    assert!(empty.air.crates[0].emptied.is_some());
}

#[test]
fn multiplayer_training_camp_and_survival_squad_start() {
    let p = crate::profile::Profile::legacy();
    let host_addr: SocketAddr = "127.0.0.1:41001".parse().unwrap();
    let ally_addr: SocketAddr = "127.0.0.1:41002".parse().unwrap();
    let mk_human = |addr, slot, name: &str, team| HumanMember {
        valley_v2: true,
        spectator: false,
        addr,
        slot,
        name: name.to_owned(),
        skin: 0,
        team,
        ready: true,
        last_seen: Instant::now(),
        ping_ms: 12,
        observe: (0, None),
        inventory_seq: 0,
        last_input_seq: 0,
        motion: Default::default(),
        pending_jump: 0,
        input_time: Instant::now(),
        last_ack_event_id: 0,
    };

    // 1. Multiplayer Training Camp starts cleanly with 1+ humans, 44x44 facility board & replenishing racks.
    let mut room = Room {
        profile_name: "Official".into(),
        package: crate::transfer::Package::new(p.clone()),
        custom_map: None,
        code: "TRN1".into(),
        host_addr,
        config: RoomConfig::training(),
        humans: vec![mk_human(host_addr, 0, "Host", 0)],
        bots: vec![],
        running: None,
    };
    let inits = room.start_match(&p.tuning, &p.weapons);
    assert_eq!(inits.len(), 1);
    assert!(inits[0].1.config.is_training());
    assert_eq!(inits[0].1.board_side, 44);
    let rm = room.running.as_ref().unwrap();
    assert!(rm.battle.board.observation_windows);
    assert_eq!(rm.battle.prep_timer, 0.0);
    assert!(rm.training_racks.len() >= 25);
    assert!(!rm.battle.drops.is_empty());
    assert_eq!(rm.training_dummy_slots.len(), 3);
    assert_eq!(rm.training_sparring_slots.len(), 2);

    // 2. Multiplayer Survival supports Duo/Squad teams without forcing Solo.
    let mut sroom = Room {
        profile_name: "Official".into(),
        package: crate::transfer::Package::new(p.clone()),
        custom_map: None,
        code: "SRV2".into(),
        host_addr,
        config: RoomConfig {
            survival: true,
            control_point: false,
            team_preset: 1, // Duo
            ..RoomConfig::default()
        },
        humans: vec![
            mk_human(host_addr, 0, "Host", 0),
            mk_human(ally_addr, 1, "Ally", 0),
        ],
        bots: vec![],
        running: None,
    };
    let sinits = sroom.start_match(&p.tuning, &p.weapons);
    assert_eq!(sinits.len(), 2);
    assert!(sinits[0].1.config.is_survival());
    assert_eq!(sinits[0].1.config.team_preset, 1);
    assert!(sroom.running.as_ref().unwrap().battle.survival.is_some());
    sroom.running=None;
    sroom.custom_map=Some(crate::editor::ruins::Ruin::Archipelago.packet());
    let starts=sroom.start_match(&p.tuning,&p.weapons);
    assert_eq!(starts.len(),2);
    for (_,init) in starts {
        let board=crate::net::protocol::decode_board_rle(init.board_side,&init.board_rle);
        assert_eq!(board.survey(),Some(crate::editor::delta::Survey::Archipelago));
        assert!(!board.water(Vec2::from_array(init.survival_geometry.unwrap()[2])));
        assert!(init.spawn_points.iter().all(|&(x,y)|!board.water(crate::editor::board::center(ivec2(x.into(),y.into())))));
    }
}

#[test]
fn parity_wire_fire_and_anonymous_laser() {
    use crate::editor::{
        board::center,
        combat::{guards::FIRST, survival},
    };
    let mut world = Box::new(crate::game::Game::for_map(survival::solo()));
    let b = world.battle.as_mut().unwrap();
    b.survival.as_mut().unwrap().posts = crate::editor::combat::guards::defaults(&b.board, 42);
    b.set_human_spawn_choice(crate::editor::combat::SpawnChoice::Point(0));
    b.request_human_respawn();
    world.update(1. / 60., Default::default());
    let mut rm = RunningMatch {
        deploy_seq: [0; MAX_SLOTS],
        match_id: 1,
        starts: vec![],
        paths: VecDeque::new(),
        shot_count: [0; MAX_SLOTS],
        battle: MatchWorld(world),
        tick: 1,
        next_event_id: 0,
        event_ring: VecDeque::new(),
        recent_sounds: vec![],
        prev_kill_count: 0,
        ended: false,
        training_racks: vec![],
        training_wood_cells: vec![],
        training_replenish_timer: 0.0,
        training_restore_timer: 0.0,
        training_restore_flash: 0.0,
        training_next_drop_id: 0,
        training_dummy_slots: vec![],
        training_sparring_slots: vec![],
        training_respawn_timers: [0.0; MAX_SLOTS],
    };
    let h = HumanMember {
        valley_v2: true,
        spectator: false,
        addr: "127.0.0.1:1".parse().unwrap(),
        slot: 0,
        name: String::new(),
        skin: 0,
        team: 0,
        ready: true,
        last_seen: Instant::now(),
        ping_ms: 0,
        observe: (0, None),
        inventory_seq: 0,
        last_input_seq: 0,
        motion: Default::default(),
        pending_jump: 0,
        input_time: Instant::now(),
        last_ack_event_id: 0,
    };
    use crate::{
        attachments::AttachmentKind::Laser,
        grenade::{GrenadeKind, Loadout},
    };
    let b = &mut rm.battle;
    b.board = crate::editor::board::Board::blank();
    let eye = center(ivec2(4, 4));
    b.fighters[0].as_mut().unwrap().pos = eye;
    let guard = b.fighters[FIRST].as_mut().unwrap();
    guard.pos = eye + Vec2::X * 410.;
    guard.facing = -Vec2::X;
    guard.loadout = Loadout::single_weapon(WeaponKind::Carbine);
    guard
        .loadout
        .slot_attachments_mut(guard.loadout.active)
        .unwrap()
        .slots[Laser.slot().index()] = Some(Laser);
    let map = b.map_view();
    b.grenades
        .detonate_immediate(GrenadeKind::Incendiary, eye + Vec2::Y * 96., None, map);
    for _ in 0..60 {
        b.grenades.step(map, 1. / 60.);
    }
    let check = |spectator| {
        let viewer = HumanMember {
            spectator,
            ..h.clone()
        };
        let packet = ServerPacket::Snapshot(build_snapshot_for_human(false, true, &rm, &viewer));
        let bytes = encode_packet(&packet).unwrap();
        let Some(ServerPacket::Snapshot(s)) = decode_packet(&bytes) else {
            panic!()
        };
        let active: Vec<_> = rm
            .battle
            .grenades
            .fires
            .iter()
            .flat_map(|z| &z.patches)
            .filter(|p| p.active)
            .collect();
        assert!(active.len() > 1);
        assert_eq!(active.len(), s.fire_zones.len());
        for (p, w) in active.iter().zip(&s.fire_zones) {
            assert_eq!(
                (p.pos, p.remaining, p.radius),
                (vec2(w.x, w.y), w.remaining, w.radius)
            );
        }
        let seen = s.fighters.iter().find(|f| usize::from(f.slot) == FIRST);
        if spectator {
            assert!(seen.unwrap().held_attachments.slots.contains(&Some(Laser)));
        } else {
            assert!(seen.is_none());
            let line = s.trails.iter().find(|t| t.lane == u16::MAX).unwrap();
            assert_eq!(line.owner, u8::MAX);
            assert!(line.x0 <= eye.x + 360. && line.x1 < line.x0);
        }
        println!(
            "spectator={spectator} bytes={} patches={} guard_visible={} segments={}",
            bytes.len(),
            active.len(),
            seen.is_some(),
            s.trails.len()
        );
    };
    check(false);
    check(true);
}

#[test]
fn archipelago_snapshot() {
    use crate::editor::combat::survival;
    let mut world = Box::new(crate::game::Game::for_map(survival::solo_on(
        crate::editor::ruins::Ruin::Archipelago,
    )));
    let b = world.battle.as_mut().unwrap();

    b.set_human_spawn_choice(crate::editor::combat::SpawnChoice::Point(0));
    b.request_human_respawn();
    world.update(1. / 60., Default::default());
    let mut rm = RunningMatch {
        deploy_seq: [0; MAX_SLOTS],
        match_id: 1,
        starts: vec![],
        paths: VecDeque::new(),
        shot_count: [0; MAX_SLOTS],
        battle: MatchWorld(world),
        tick: 1,
        next_event_id: 0,
        event_ring: VecDeque::new(),
        recent_sounds: vec![],
        prev_kill_count: 0,
        ended: false,
        training_racks: Vec::new(),
        training_wood_cells: Vec::new(),
        training_replenish_timer: 0.0,
        training_restore_timer: 0.0,
        training_restore_flash: 0.0,
        training_next_drop_id: 100_000,
        training_dummy_slots: Vec::new(),
        training_sparring_slots: Vec::new(),
        training_respawn_timers: [0.0; MAX_SLOTS],
    };
    let h = HumanMember {
        valley_v2: true,
        spectator: false,
        addr: "127.0.0.1:1".parse().unwrap(),
        slot: 0,
        name: String::new(),
        skin: 0,
        team: 0,
        ready: true,
        last_seen: Instant::now(),
        ping_ms: 0,
        observe: (0, None),
        inventory_seq: 0,
        last_input_seq: 0,
        motion: Default::default(),
        pending_jump: 0,
        input_time: Instant::now(),
        last_ack_event_id: 0,
    };

    let door = rm.battle.board.house_doors()[178];
    let pane = rm.battle.board.house_panes()[254];
    rm.battle
        .board
        .set_cell(door, crate::editor::board::CellKind::Floor);
    assert!(rm.battle.shatter(pane, 0.));
    let s = build_snapshot_for_human(false, true, &rm, &h);
    assert_eq!(s.shut.len(), 178);
    assert!(!s.shut.contains(&[door.x as u16, door.y as u16]));
    assert_eq!(s.shattered[0].0, 254);
    air_loopback(&mut rm, &h);
}

#[test]
fn online_survival_auto_backfill_24_and_team_isolation() {
    use crate::net::client::NetClient;
    use std::net::UdpSocket;

    for (team_preset, human_count) in [(1u8, 2usize), (2u8, 3usize)] {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let addr = socket.local_addr().unwrap().to_string();
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = std::thread::Builder::new()
            .stack_size(32 << 20)
            .spawn(move || {
                TEST_SURVIVAL_AUTO_BACKFILL.set(true);
                serve_loop(socket, None, Some(rx));
            })
            .unwrap();

        let cfg = RoomConfig {
            survival: true,
            fog_of_war: true,
            team_preset,
            ..Default::default()
        };
        let mut cs: Vec<_> = (0..human_count)
            .map(|_| NetClient::connect(&addr).unwrap())
            .collect();
        cs[0].create_room("Host0".into(), 0, cfg);
        let deadline = Instant::now() + Duration::from_secs(8);
        while cs[0].lobby.is_none() {
            assert!(Instant::now() < deadline);
            cs[0].poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        let code = cs[0].lobby.as_ref().unwrap().code.clone();
        cs[0].host_set_config(cfg);
        for i in 1..human_count {
            cs[i].join_room(code.clone(), format!("Human{i}"), (i % 5) as u8);
        }
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            for c in &mut cs {
                c.poll();
            }
            if cs
                .iter()
                .all(|c| c.lobby.as_ref().is_some_and(|l| l.slots.len() == human_count && l.config.survival))
            {
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        for c in &cs[1..] {
            c.update_player(1, None, true);
        }
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            for c in &mut cs {
                c.poll();
            }
            if cs
                .iter()
                .all(|c| c.lobby.as_ref().is_some_and(|l| l.slots.iter().all(|s| s.ready)))
            {
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        cs[0].host_start_match();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            for c in &mut cs {
                c.poll();
            }
            if cs.iter().all(|c| {
                c.pending_match_start.is_some()
                    && c.latest_snapshot
                        .as_ref()
                        .is_some_and(|s| s.transport.is_some())
            }) {
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(6));
        }

        let init = cs[0].pending_match_start.as_ref().unwrap();
        assert_eq!(
            init.slots.len(),
            crate::editor::combat::guards::FIRST,
            "preset={team_preset} expected 24 full contestant slots"
        );
        let human_metas: Vec<_> = init.slots.iter().filter(|m| m.is_human).collect();
        let bot_metas: Vec<_> = init.slots.iter().filter(|m| !m.is_human).collect();
        assert_eq!(human_metas.len(), human_count);
        assert_eq!(bot_metas.len(), crate::editor::combat::guards::FIRST - human_count);
        for hm in &human_metas {
            assert_eq!(hm.team, 0, "all {human_count} humans should share team 0");
        }
        for bm in &bot_metas {
            assert_ne!(
                bm.team, 0,
                "backfill bot slot {} must NEVER join human team 0",
                bm.slot
            );
            assert!(bm.name.starts_with("AI-"), "bot callsign: {}", bm.name);
        }
        let snap = cs[0].latest_snapshot.as_ref().unwrap();
        assert_eq!(snap.alive_count, crate::editor::combat::guards::FIRST as u8);
        // Team privacy in transport: humans only see their own human teammates in cabin crew.
        let crew = &snap.transport.as_ref().unwrap().crew;
        assert_eq!(crew.len(), human_count);

        for c in cs.iter_mut().rev() {
            c.leave_room();
        }
        let _ = tx.send(());
        worker.join().unwrap();
    }
}
