mod lan_page;
mod airlift;
pub(crate) mod flights;
use crate::{
    arena::{CameraShake, HEIGHT, Map, MapView, WIDTH},
    armor::{ArmorLevel, ArmorState},
    audio::{GameAudio, UiSfx},
    carbine::{CarbineSound, ShotOrigin},
    editor::{
        Level, MatchConfig, MatchMode, MatchRules, PlayMode, Role, Setup, Slot,
        ai::{TeamMessage, TeamPacket, TeamSignal},
        board::{Board, CellKind, MAX_SLOTS, SIDE, TILE},
        combat::{
            GroundDrop, max_hp, KillEvent, SupplyCrate, TeamPreset, Trail, default_crate_pool,
        },
    },
    game::{DamagePopup, Game, KillVictim, MAX_HEALTH, Phase},
    gear_art::GearSprites,
    grenade::{
        ActiveGrenade, ExplosionBurst, FirePatch, FireZone, Loadout, SmokeCloud, SlotItem,
    },
    gun_settings::{Field, Tuning},
    hero::{HeroAnimation, HeroArt, HeroSkin},
    localization::Language,
    menu::{
        config::{AppSettings, BindAction},
        widgets::{
            ACCENT_GOLD, AQUA, BORDER_ACTIVE, BORDER_SUBTLE, ButtonStyle, CORAL, GOLD,
            HAIRLINE, IVORY, MUTED, MicroIcon, SEMANTIC_DANGER, SEMANTIC_OK, SURFACE_0, SURFACE_1,
            SURFACE_2, SURFACE_HOVER, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, ToastTone,
            UiHoverTracker, draw_accent_divider, draw_flat_panel, draw_flat_toast,
            draw_hairline_rect, draw_micro_icon, rpg_button, rpg_scrollbar, with_alpha,
        },
    },
    net::{
        DEFAULT_SERVER_ADDR,
        client::NetClient,
        protocol::{
            F_BURNING, F_IN_SMOKE, F_INVULN, F_RELOADING, F_RUNNING, INPUT_ADS, INPUT_CYCLE_MODE,
            INPUT_DROP_SPARE, INPUT_HAS_PING, INPUT_HAS_THROW, INPUT_HELD,
            INPUT_JUMP, INPUT_PRESSED, INPUT_RELOAD, INPUT_RUN, MatchInit, MatchSlotMeta,
            NetEventKind, NetFighter, NetInput, NetPrepAction, NetSpawnChoice, RoomConfig,
            WorldSnapshot, armor_from_u8, bot_preset_count, bot_preset_name, bot_preset_role,
            decode_board_rle, fire_mode_from_u8, grenade_from_u8, grenade_to_u8,
            kill_cause_from_u8, sanitize_nickname, sanitize_room_code, skin_from_u8, skin_to_u8,
            sound_kind_from_u8, team_preset_from_u8, team_signal_from_u8, team_signal_to_u8,
            weapon_from_u8, weapon_to_u8,
        },
    },
    pixel_text::{height, label, label_shadow, width},
    sound_cue::SoundCue,
    sound_print::{
        SoundEvent, SoundKind, SoundPrint, advance_sound_prints, propagate_sound_on_board,
    },
    training::TargetSettings,
    view,
    weapon::{GRIP_HEIGHT, WeaponKind},
    weapon_art::WeaponSprites,
    weapon_settings::WeaponProfiles,
};
use macroquad::prelude::*;

const TEAM_COLORS: [Color; 8] = [
    color_u8!(94, 219, 199, 255),
    color_u8!(251, 153, 108, 255),
    color_u8!(158, 180, 254, 255),
    color_u8!(221, 164, 232, 255),
    color_u8!(247, 206, 114, 255),
    color_u8!(132, 214, 128, 255),
    color_u8!(245, 134, 165, 255),
    color_u8!(128, 204, 240, 255),
];

// Keep the original Tab/F defaults and never steal a rebound key.
fn default_alias(
    settings: &AppSettings,
    action: BindAction,
    default: KeyCode,
    alias: KeyCode,
) -> bool {
    use crate::menu::config::InputBind;
    let kb = settings.keybinds;
    kb.get(action) == InputBind::Key(default)
        && is_key_pressed(alias)
        && !BindAction::ALL
            .into_iter()
            .any(|a| kb.get(a) == InputBind::Key(alias))
}

fn team_color(team: u8) -> Color {
    TEAM_COLORS[usize::from(team) % TEAM_COLORS.len()]
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextField {
    None,
    LanAddr,
    ServerAddr,
    RoomCode,
}

pub(crate) fn ground_drop(d: &crate::net::protocol::NetDrop) -> GroundDrop {
    GroundDrop {
        death: d.cache,
        landing: None,
        id: d.id,
        origin: vec2(d.x, d.y),
        pos: vec2(d.x, d.y),
        item: d.to_item(),
        ttl: d.ttl,
        age: d.age,
    }
}

fn snapshot_armor(f: &NetFighter) -> ArmorState {
    ArmorState {
        level: armor_from_u8(f.armor_lv),
        durability_units: f.armor_hp.max(0.0) as u32,
    }
}

struct InterpFighter {
    render_pos: Vec2,
    target_pos: Vec2,
    aim: Vec2,
    last: NetFighter,
    seen_tick: u32,
}

mod motion;

#[derive(Default)]
struct DeploymentRequest {
    seq: u32,
    point: Option<u8>,
    ready: bool,
    resend_at: f32,
}

impl DeploymentRequest {
    fn select(&mut self, point: u8, ready: bool) {
        self.seq += 1;
        self.point = Some(point);
        self.ready = ready;
        self.resend_at = 0.;
    }

    fn packet(&mut self, now: f32, match_id: u64) -> Option<crate::net::protocol::ClientPacket> {
        let point = self.point?;
        if now < self.resend_at {
            return None;
        }
        self.resend_at = now + 0.12;
        Some(crate::net::protocol::ClientPacket::Deploy {
            match_id,
            seq: self.seq,
            point,
            ready: self.ready,
        })
    }
}

#[test]
fn survival_selection_retries() {
    use crate::net::protocol::ClientPacket;
    let mut pending = DeploymentRequest::default();
    pending.select(3, false);
    assert!(matches!(pending.packet(0., 14), Some(ClientPacket::Deploy { match_id: 14, seq: 1, point: 3, ready: false })));
    assert!(pending.packet(0.05, 14).is_none());
    assert!(pending.packet(0.13, 14).is_some());
    pending.select(7, true);
    assert!(matches!(pending.packet(0.14, 14), Some(ClientPacket::Deploy { match_id: 14, seq: 2, point: 7, ready: true })));
}

#[cfg(feature = "review")]
#[path = "online/review.rs"]
pub mod review;

struct OnlineMatchState {
    init: MatchInit,
    game: Box<Game>,
    tuning: Tuning,
    profiles: WeaponProfiles,
    camera: MapView,
    camera_shake: CameraShake,
    minimap_cache: view::MinimapCache,
    ping_wheel: view::PingWheelUi,
    result_ui: view::ResultScreenState,
    slots_meta: [Option<MatchSlotMeta>; MAX_SLOTS],
    fighters: [Option<InterpFighter>; MAX_SLOTS],
    heard_initial_world: bool,
    local_pred_pos: Vec2,
    local_pred_height: f32,
    motion: motion::Prediction,
    deck_elapsed:f32,
    flight_prediction:airlift::Prediction,
    last_air_aim: Option<Vec2>,
    local_hurt_flash: f32,
    local_prev_hp: f32,
    aim_dir: Vec2,
    input_accum: f32,
    atlas:view::atlas::MapInput,
    ui_holds_trigger: bool,
    observe_seq: u32,
    observe_target: Option<u8>,
    observe_retry: f32,
    spectator_free: bool,
    spectator_target_zoom: f32,
    prev_fire_down: bool,
    prev_ads_down: bool,
    last_snapshot: Option<WorldSnapshot>,
    snapshot_clock: f32,

    inventory: crate::inventory_ui::InventoryUi,
    deploy: DeploymentRequest,
    inventory_seq: u32,
    pending_inventory: std::collections::VecDeque<(u32, crate::inventory_action::InventoryAction)>,
    resend_at: f32,
    predicted: FirePrediction,
    flights: flights::Flights,
    pause_open: bool,
    local_kills: u32,
}

fn build_fire_zones_from_patches(zones: &[crate::net::protocol::NetZone]) -> Vec<FireZone> {
    if zones.is_empty() {
        return Vec::new();
    }
    let mut patches = Vec::with_capacity(zones.len());
    let mut max_rem = 0.1f32;
    for z in zones {
        max_rem = max_rem.max(z.remaining);
        patches.push(FirePatch {
            pos: vec2(z.x, z.y),
            radius: z.radius.max(7.0),
            delay: 0.0,
            remaining: z.remaining,
            active: true,
            seed: ((z.x as u32 / 16).wrapping_mul(73856093)
                ^ (z.y as u32 / 16).wrapping_mul(19349663)) as u8,
        });
    }
    vec![FireZone {
        owner: None,
        origin: vec2(zones[0].x, zones[0].y),
        elapsed: 1.0,
        remaining: max_rem,
        next_spread: f32::INFINITY,
        patches,
    }]
}

impl OnlineMatchState {
    fn from_init(
        init: MatchInit,
        tuning: Tuning,
        targets: TargetSettings,
        profiles: &WeaponProfiles,
    ) -> Self {
        let mut board = decode_board_rle(init.board_side, &init.board_rle);
        if init.config.is_training() {
            board.observation_windows = true;
        }
        let mut slots_meta: [Option<MatchSlotMeta>; MAX_SLOTS] = std::array::from_fn(|_| None);
        let mut slots = [Slot::empty(ivec2(2, 2)); MAX_SLOTS];
        let mut teams = [0u8; MAX_SLOTS];
        for (i, t) in teams.iter_mut().enumerate() {
            *t = i as u8;
        }
        let mut local_skin = HeroSkin::Default;
        for (idx, m) in init.slots.iter().enumerate() {
            let s = usize::from(m.slot);
            if s >= MAX_SLOTS {
                continue;
            }
            slots_meta[s] = Some(m.clone());
            teams[s] = m.team;
            let sp_tile = init
                .spawn_points
                .get(idx % init.spawn_points.len().max(1))
                .map_or(ivec2(2, 2), |&(x, y)| ivec2(i32::from(x), i32::from(y)));
            let role = if m.slot == init.local_slot {
                local_skin = skin_from_u8(m.skin);
                Role::Human
            } else if m.is_human {
                // Non-local human uses a non-Human role in Setup so `setup.human()`
                // uniquely identifies `init.local_slot`; custom nickname & skin are
                // driven via `Battle::slot_names` + `Battle::slot_skins`.
                Role::Bot(Level::Hard)
            } else {
                bot_preset_role(m.bot_preset)
            };
            slots[s] = Slot {
                role,
                weapon: WeaponKind::Carbine,
                tile: sp_tile,
                armor: ArmorLevel::Lv1,
            };
        }

        let mut rules = MatchRules::default();
        rules.play_mode = if init.config.is_survival() {
            PlayMode::Survival
        } else if init.config.is_control_point() {
            PlayMode::ControlPoint
        } else {
            PlayMode::TeamDeathmatch
        };
        rules.team_preset = team_preset_from_u8(init.config.team_preset);
        rules.teams = teams;
        rules.spawn_point_count =
            init.spawn_points.len().clamp(4, crate::editor::combat::guards::FIRST) as u8;

        let config = MatchConfig {
            mode: MatchMode::LoadoutDeathmatch,
            target_kills: init.config.target_kills.max(5),
            crate_interval: init.config.crate_interval.clamp(8, 90),
            crate_count: init.config.crate_count.clamp(1, 6),
            crate_pool: default_crate_pool(),
        };

        let setup = Setup {
            seed: init.seed,
            board,
            slots,
            // Free camera bypasses fog at draw time. Following uses the seat’s vision.
            fog_of_war: init.config.fog_of_war,
            config,
            rules,
        };
        let map = Map::Skirmish(setup);
        let mut game = Box::new(Game::with_tuning(map, tuning, targets, profiles.clone()));
        game.player_skin = local_skin;
        game.player.skin = local_skin;
        game.phase = Phase::Fighting;
        if let Some(b) = game.battle.as_mut() {
            b.enable_server_authoritative();
            if let (Some(round), Some([a, c, focus])) = (&mut b.survival, init.survival_geometry) {
                // A network client must wait for the host-only plan before drawing routes.
                round.editable = false;
                round.posts.clear();
                round.rich = [a, c].map(Vec2::from_array);
                round.focus = Vec2::from_array(focus);
                // The client only displays the authority's nearby drops.
                b.drops.clear();
            }
            b.spawn_points = init
                .spawn_points
                .iter()
                .map(|&(x, y)| ivec2(i32::from(x), i32::from(y)))
                .collect();
            for m in &init.slots {
                let s = usize::from(m.slot);
                if s < MAX_SLOTS {
                    b.rules.teams[s] = m.team;
                    b.set_slot_skin(s, skin_from_u8(m.skin));
                    if m.is_human || !m.name.is_empty() {
                        b.set_slot_name(s, Some(m.name.clone()));
                    }
                }
            }
        }

        let world_mid = Vec2::splat(board.size() * 0.5);
        let camera = MapView::follow(map, world_mid);
        Self {
            init,
            game,
            tuning,
            profiles: profiles.clone(),
            camera,
            camera_shake: CameraShake::default(),
            minimap_cache: view::MinimapCache::new(),
            ping_wheel: view::PingWheelUi::default(),
            result_ui: view::ResultScreenState::default(),
            slots_meta,
            fighters: std::array::from_fn(|_| None),
            heard_initial_world: false,
            local_pred_pos: world_mid,
            local_pred_height: 0.0,
            motion: Default::default(),
            deck_elapsed:0.,
            flight_prediction:Default::default(),
            last_air_aim: None,
            local_hurt_flash: 0.0,
            local_prev_hp: max_hp(),
            aim_dir: Vec2::X,
            input_accum: 0.0,
            atlas:Default::default(),
            ui_holds_trigger: false,
            observe_seq: 0,
            observe_target: None,
            observe_retry: 0.,
            spectator_free: true,
            spectator_target_zoom: 1.,
            prev_fire_down: false,
            prev_ads_down: false,
            last_snapshot: None,
            snapshot_clock: 0.,

            inventory: Default::default(),
            deploy: DeploymentRequest::default(),
            inventory_seq: 0,
            pending_inventory: Default::default(),
            resend_at: 0.,
            predicted: Default::default(),
            flights: Default::default(),
            pause_open: false,
            local_kills: 0,
        }
    }

    fn slot_team(&self, slot: u8) -> u8 {
        self.slots_meta
            .get(usize::from(slot))
            .and_then(|m| m.as_ref())
            .map_or(slot, |m| m.team)
    }

    fn shot_feedback(&mut self, w: WeaponKind) {
        if w == WeaponKind::Shotgun {
            self.game.player.shotgun.trigger_shot_visual();
            crate::client_app::shot_shake(&mut self.camera_shake, &self.game, w);
        } else if w == WeaponKind::Crossbow {
            self.game.player.crossbow.trigger_shot_visual();
            crate::client_app::shot_shake(&mut self.camera_shake, &self.game, w);
        } else if w.magazine_fed() {
            self.game.player.carbine.trigger_shot_visual(self.aim_dir);
            crate::client_app::shot_shake(&mut self.camera_shake, &self.game, w);
        } else if matches!(w, WeaponKind::Dagger | WeaponKind::Saber) {
            self.game.player.dagger.advance(0.0, true);
        }
        if w.magazine_fed() || matches!(w, WeaponKind::Shotgun | WeaponKind::Crossbow) {
            let shot_origin = self
                .game
                .player
                .muzzle(w)
                .with_flash(self.game.player.gun_for(w).map_or(1., |s| s[Field::Flash]));
            if w == WeaponKind::Crossbow {
                self.game.carbine_effects.flash_only(&shot_origin);
            } else {
                self.game.carbine_effects.spawn_shot_visuals(shot_origin);
            }
        }
    }

    fn apply_snapshot(
        &mut self,
        snap: WorldSnapshot,
        events: Vec<crate::net::protocol::NetEvent>,
        audio: &mut GameAudio,
        now_clock: f32,
    ) {
        let ls = self.init.local_slot;
        let ls_idx = usize::from(ls);
        if let Some(b) = self.game.battle.as_mut() {
            if matches!(b.board.side(), 193 | 255 | 384) {
                for &(id, time) in &snap.shattered {
                    if let Some(&t) = b.board.house_panes().get(id as usize) {
                        if b.shatter(t, time) && self.heard_initial_world && snap.time - time < 0.35
                        {
                            let eye = if self.init.spectator {
                                self.camera.offset + vec2(WIDTH, HEIGHT) * 0.5
                            } else {
                                self.local_pred_pos
                            };
                            audio.glass(
                                &b.board,
                                eye,
                                crate::editor::board::center(t),
                                self.camera,
                            );
                        }
                    }
                }
                self.heard_initial_world = true;
                for &t in b.board.house_doors() {
                    let close = snap.shut.contains(&[t.x as u16, t.y as u16]);
                    if close != b.board.wall(t) {
                        b.board.set_cell(
                            t,
                            if close {
                                CellKind::StoneHigh
                            } else {
                                CellKind::Floor
                            },
                        );
                        b.board_version = b.board_version.wrapping_add(1);
                    }
                }
            }
        }
        let my_team = self.slot_team(ls);

        if self
            .pending_inventory
            .front()
            .is_some_and(|(seq, _)| *seq <= snap.inventory_ack)
        {
            self.pending_inventory.pop_front();
            self.resend_at = 0.;
        }
        if let Some(b)=self.game.battle.as_mut(){
            // Remove the carrier transform from reconciliation error. Only the
            // passenger's relative footsteps need prediction and replay.
            let p=&mut self.game.player;
            if let Some(old)=b.survival.iter().flat_map(|r|&r.boats).find(|v|v.line.is_some() && v.deck().holds(p.pos))
                && let Some(new)=snap.boats.iter().find(|v|v.line==old.line){
                p.pos=new.deck().world(old.deck().local(p.pos));
            }
            crate::editor::combat::survival::fleet::sync_decks(&mut b.board,&snap.boats);
        }
        for f in &snap.fighters {
            let idx = usize::from(f.slot);
            if idx >= MAX_SLOTS {
                continue;
            }
            let pos = vec2(f.x, f.y);
            let aim = vec2(f.aim_x, f.aim_y).normalize_or_zero();
            if f.slot == ls {
                let deployed = f.hp > 0.
                    && self.fighters[idx]
                        .as_ref()
                        .is_none_or(|prev| prev.last.hp <= 0.);
                let riding=snap.boats.iter().any(|v|v.seats.contains(&Some(ls)));
                let walking=!snap.transport.as_ref().is_some_and(|r|r.rider(idx).is_some()) && snap.boats.iter().filter(|b|b.line.is_some()).any(|b|b.deck().holds(pos)||b.deck().walkway(pos));
                let transfer=(riding||walking)!=self.game.player.on_deck;
                self.game.player.on_deck=riding||walking;
                if deployed || transfer || f.hp <= 0. || snap.prep_timer > 0. {
                    self.flights.reset_local();
                    self.predicted = FirePrediction { confirmed: snap.local_shots, ..Default::default() };
                    self.prev_fire_down = false;
                }
                if deployed {
                    self.camera = MapView::follow(self.game.map, pos);
                    self.camera_shake = CameraShake::default();
                    self.aim_dir = aim;
                    self.local_pred_height = f.lift;
                    self.game.player.grenade_hand.reset();
                    self.game.player.scroll_cooldown = 0.;
                    self.game.player.switch_timer = 0.;
                    self.game.player.weapon = None;
                }
                let map = self.game.live_map();
                self.motion.reconcile(
                    &mut self.game.player, map, pos, f.lift, snap.local_motion,
                    snap.tick, snap.ack_input_seq, snap.transport.as_ref().is_some_and(|r|r.rider(idx).is_some()) || self.game.battle.as_ref().is_some_and(|b|b.airborne(idx)) || deployed || transfer || riding || f.hp <= 0. || snap.prep_timer > 0.,
                );
                self.local_pred_pos = self.game.player.pos;
                self.local_pred_height = self.game.player.height;
            }
            if let Some(existing) = self.fighters[idx].as_mut() {
                if existing.render_pos.distance(pos) > 56.0 || self.game.battle.as_ref().is_some_and(|b|b.board.on_cruise(pos)) {
                    existing.render_pos = pos;
                }
                existing.target_pos = pos;
                if aim.length_squared() > 0.01 {
                    existing.aim = aim;
                }
                existing.last = *f;
                existing.seen_tick = snap.tick;
            } else {
                self.fighters[idx] = Some(InterpFighter {
                    render_pos: pos,
                    target_pos: pos,
                    aim: if aim.length_squared() > 0.01 {
                        aim
                    } else {
                        Vec2::X
                    },
                    last: *f,
                    seen_tick: snap.tick,
                });
            }
        }
        // Clear fighters hidden by server fog of war
        let meta = &self.slots_meta;
        for (i, slot) in self.fighters.iter_mut().enumerate() {
            let team = meta
                .get(i)
                .and_then(|m| m.as_ref())
                .map_or(i as u8, |m| m.team);
            if let Some(f) = slot.as_ref()
                && f.seen_tick != snap.tick
                && i as u8 != ls
                && team != my_team
            {
                *slot = None;
            }
        }

        // Sync snapshot into shadow Game + Battle

        let elapsed=(snap.time-self.game.time).clamp(0.,0.25);
        self.game.advance_sparks(elapsed);
        self.game.time = snap.time;
        if snap.match_ended {
            self.game.phase = if snap.winner_team == Some(my_team) {
                Phase::Won
            } else {
                Phase::Lost
            };
        } else {
            self.game.phase = Phase::Fighting;
        }

        if let Some(b) = self.game.battle.as_mut() {
            b.time = snap.time;
            if let Ok(scores)=snap.team_scores.as_slice().try_into(){b.team_scores=scores;}
            b.gold[ls_idx] = snap.local_gold;
            b.owned_weapon[ls_idx] = snap.owned;
            b.pending_armor[ls_idx] = snap.bought_armor;
            b.pending_ammo_packs[ls_idx] = snap.ammo_packs;
            b.zones = snap
                .control_zones
                .iter()
                .map(|z| crate::editor::combat::ControlZone {
                    id: z.id,
                    pos: Vec2::from_array(z.pos),
                    radius: z.radius,
                    remaining: z.remaining,
                    max_duration: z.max_duration,
                    owner: z.owner,
                    contested: z.contested,
                    team_counts: z.team_counts,
                })
                .collect();
            b.prep_timer = snap.prep_timer;
            if let Some(round) = &mut b.survival {
                self.deck_elapsed=0.;
                round.flight.clone_from(&snap.transport);
                self.flight_prediction.snapshot(&mut round.flight,ls_idx,&b.board,snap.ack_input_seq);
                round.boats.clone_from(&snap.boats);
                round.air = snap.air.clone();
                round.online_alive = Some(snap.alive_count);
                round.warnings.clone_from(&snap.warnings);
                round.guard_positions.clone_from(&snap.guard_positions);
                round.editable = snap.guard_plan.is_some() || !snap.guard_positions.is_empty();
                if let Some((rev,posts))=&snap.guard_plan && *rev>=round.revision {
                    round.posts.clone_from(posts);
                    round.revision=*rev;
                }
                b.selected_spawn.fill(None);
                if snap.deploy_ack >= self.deploy.seq {
                    self.deploy.point = None;
                }
            }
            for i in 0..MAX_SLOTS {
                b.prep_ready[i] = (snap.prep_ready_mask >> i) & 1 != 0;
            }
            for st in &snap.stats {
                let idx = usize::from(st.slot);
                if idx < MAX_SLOTS {
                    b.stats[idx].eliminations = st.eliminations;
                    b.stats[idx].deaths = st.deaths;
                    b.stats[idx].environment = st.environment.map(|(tag,t)| (kill_cause_from_u8(tag, 0), t));
                    b.stats[idx].damage = st.damage;
                }
            }
            b.sync_online_local_respawn(
                ls_idx,
                snap.local_respawn_timer,
                weapon_from_u8(snap.local_pending_weapon),
                grenade_from_u8(snap.local_pending_throwable),
                snap.local_selected_spawn.map(NetSpawnChoice::to_engine),
                snap.local_locked_weapons,
            );
            if self.init.config.is_control_point() {
                b.owned_weapon[ls_idx] = snap.owned;
                b.pending_throwable[ls_idx] = snap.bought_throw;
            }
            for &(ally_slot, spawn_pt) in &snap.ally_spawns {
                let idx = usize::from(ally_slot);
                if idx < MAX_SLOTS && idx != ls_idx {
                    b.selected_spawn[idx] =
                        Some(crate::editor::combat::SpawnChoice::Point(usize::from(spawn_pt)));
                }
            }
            b.crates = snap
                .crates
                .iter()
                .map(|c| SupplyCrate {
                    id: c.id,
                    tile: ivec2((c.x / TILE).floor() as i32, (c.y / TILE).floor() as i32),
                    pos: vec2(c.x, c.y),
                    age: c.age,
                })
                .collect();
            b.drops = snap
                .drops
                .iter()
                .map(ground_drop)
                .collect();
            for (i, m) in b.marks.iter_mut().enumerate() {
                if i != ls_idx {
                    *m = None;
                }
            }
            for &(i, p) in &snap.waypoints {
                if let Some(m) = b.marks.get_mut(i as usize) {
                    *m = Some(Vec2::from_array(p));
                }
            }
            for dtile in &snap.damaged_tiles {
                let tx = i32::from(dtile.x);
                let ty = i32::from(dtile.y);
                if tx >= 0 && ty >= 0 && (tx as usize) < SIDE && (ty as usize) < SIDE {
                    let tile=ivec2(tx,ty);
                    if dtile.hp==u16::MAX {b.scorched.insert(tile);continue;}
                    let pos=crate::editor::board::center(tile);
                    if b.obstacle_hp(tile)>dtile.hp && self.local_pred_pos.distance(pos)<320. {
                        crate::game::burst(&mut self.game.sparks,pos,crate::game::SparkKind::Dust,if dtile.hp==0 {14}else{5});
                        audio.play_cue(SoundCue::BulletWallHit{pos},self.local_pred_pos,now_clock);
                    }
                    if dtile.hp==0 && b.board.damageable(tile){
                        b.board.set_cell(tile,CellKind::Floor);
                        b.board_version=b.board_version.wrapping_add(1);
                    } else if self.init.config.is_training() && dtile.hp > 0 && b.board.cell_kind(tile) == CellKind::Floor {
                        let orig = training_template_board().cell_kind(tile);
                        if orig.destructible() {
                            b.board.set_cell(tile, orig);
                            b.board_version = b.board_version.wrapping_add(1);
                        }
                    }
                    b.obstacle_hp[ty as usize * SIDE + tx as usize] = dtile.hp;
                }
            }
            b.team_chat_log = snap
                .team_pings
                .iter()
                .map(|tp| TeamMessage {
                    sender: usize::from(tp.sender),
                    team: tp.team,
                    time: tp.time,
                    packet: TeamPacket::quick(
                        team_signal_from_u8(tp.signal),
                        tp.has_pos.then(|| vec2(tp.x, tp.y)),
                        None,
                    ),
                })
                .collect();
            b.grenades.active = snap
                .grenades
                .iter()
                .map(|g| ActiveGrenade {
                    flight_id: g.flight_id,
                    owner: None,
                    kind: grenade_from_u8(g.kind),
                    pos: vec2(g.x, g.y),
                    vel: Vec2::ZERO,
                    height: g.z,
                    vz: 0.0,
                    gravity: 0.0,
                    fuse: g.fuse_left,
                    bounces: g.bounces,
                    spin: snap.time * 8.0,
                    stopped: g.z <= 0.5,
                })
                .collect();
            b.grenades.smokes = snap
                .smoke_zones
                .iter()
                .map(|z| SmokeCloud {
                    pos: vec2(z.x, z.y),
                    radius: z.radius,
                    remaining: z.remaining,
                    max_duration: 14.0,
                })
                .collect();
            b.visible_lasers = snap
                .trails
                .iter()
                .filter(|t| t.lane == u16::MAX)
                .map(|t| crate::laser::Beam {
                    start: vec2(t.x0, t.y0),
                    end: vec2(t.x1, t.y1),
                    hit: t.terminal,
                })
                .collect();
            b.grenades.fires = build_fire_zones_from_patches(&snap.fire_zones);

            // Feed directional sound radar (exact single-player acoustic propagation)
            let listener_pos = self.local_pred_pos;
            for se in &snap.sound_events {
                let kind = sound_kind_from_u8(se.kind);
                let src = (se.source != 255).then(|| usize::from(se.source));
                let mut raw = SoundEvent::with_loudness(src, vec2(se.x, se.y), kind, se.loudness);raw.door=se.door;
                if let Some((apparent_pos, eff_dist)) =
                    propagate_sound_on_board(&b.board, listener_pos, raw)
                    && let Some(intensity) = SoundKind::intensity_for_loudness(se.loudness, eff_dist)
                {
                    audio.spatial_cue(
                        &b.board,
                        listener_pos,
                        raw,
                        self.camera,
                        apparent_pos,
                        eff_dist,
                    );
                    if src == Some(ls_idx) {
                        continue;
                    }
                    self.game.sound_prints.push(SoundPrint {
                        source: src,
                        pos: apparent_pos,
                        kind,
                        intensity,
                        age: 0.0,
                        ttl: kind.ttl(),
                    });
                }
            }
            if self.game.sound_prints.len() > 28 {
                let drop_n = self.game.sound_prints.len() - 28;
                self.game.sound_prints.drain(..drop_n);
            }

            // Zero out HP for enemies hidden by fog so draw_world skips them
            for i in 0..MAX_SLOTS {
                if i != ls_idx
                    && self.fighters[i].is_none()
                    && let Some(bf) = b.fighters[i].as_mut()
                {
                    bf.hp = 0.0;
                }
            }
        }


        self.game.crossbow_bolts.clear();
        self.game.training_throws.clear();
        use crate::game::{ThrowLocation, LandedWeapon};
        self.game.spear_location = ThrowLocation::Carried;
        self.game.dagger_location = ThrowLocation::Carried;
        for &(owner, kind, pos, dir, height) in &snap.landed {
            let item = ThrowLocation::Dropped(LandedWeapon {
                kind, grip: Vec2::from_array(pos), direction: Vec2::from_array(dir), height
            });
            if owner != ls {
                self.game.training_throws.push(item);
            } else if kind == WeaponKind::Dagger {
                self.game.dagger_location = item;
            } else {
                self.game.spear_location = item;
            }
        }
        for &(kind, pos, dir, height) in &snap.projectiles {
            let pos = Vec2::from_array(pos);
            let dir = Vec2::from_array(dir);
            if kind == WeaponKind::Crossbow {
                self.game.crossbow_bolts.push(crate::game::CrossbowBolt {
                    launch: 0,
                    settings: self.game.player.crossbow.settings,
                    pos,
                    vel: dir,
                    height,
                    distance: 0.,
                });
            } else {
                self.game
                    .training_throws
                    .push(crate::game::ThrowLocation::network_flight(
                        kind, pos, dir, height,
                    ));
            }
        }
        // Sync full 4-slot loadout, active slot, weapon, ammo, reserve, fire mode into shadow Player
        if let Some(lf) = self.fighters[ls_idx].as_ref().map(|f| f.last) {
            if lf.hp < self.local_prev_hp - 0.05 && lf.hp > 0.0 {
                self.local_hurt_flash = 0.16;
                if lf.flags & F_BURNING != 0 {
                    self.game.player.interrupt_ads();
                }
                if self.game.player.active_stat(Field::Stability, 100.) < 100. {
                    self.aim_dir = self.fighters[ls_idx].as_ref().unwrap().aim;
                }
            }
            self.local_prev_hp = lf.hp;

            // Keep the selected replica until the server has processed that input.
            // Only the returned slot and phase decide acceptance.
            let selecting = self.predicted.selection > snap.ack_input_seq;
            let prev = &self.game.player.inventory;
            if lf.hp > 0.
                && prev.treatment.using.is_some()
                && snap.inventory.treatment.using.is_none()
                && prev.used_capacity() > snap.inventory.used_capacity()
            {
                audio.item();
            }
            self.game.player.inventory = snap.inventory.clone();
            if !selecting {
                let mut loadout = Loadout::empty();
                for s_idx in 0..4 {
                    loadout.slots[s_idx] = snap.local_loadout[s_idx].map(|e| e.to_engine());
                }
                loadout.thrown = snap.local_thrown;
                loadout.active = usize::from(snap.local_active_slot).min(3);
                let changed = self.game.player.loadout.active != loadout.active
                    || self.game.player.loadout.active_item() != loadout.active_item();
                self.game.player.loadout = loadout;
                if changed {
                    self.predicted.local_reload = false;
                    self.predicted.reload = 0;
                    self.predicted.interrupt();
                    self.motion.cancel_recoil();
                    self.game.player.start_switch();
                    self.game.player.apply_active_slot(false);
                    self.game.player.grenade_hand.reset();
                }

                // Only reconcile an acknowledged selection. A rejected swap must not
                // impose a second full draw, and respawn clears any previous lock.
                self.game.player.switch_timer = snap.local_motion.switch_left;
                let active_weapon = match loadout.active_item() {
                    Some(SlotItem::Weapon(w)) => Some(w),
                    Some(SlotItem::Throwable(_)) => None,
                    None => None,
                };
                if let Some(wk) = active_weapon {
                    if self.game.player.weapon != Some(wk) {
                        self.game.player.equip_fresh(wk);
                        self.game.player.weapon = Some(wk);
                    }
                    let reserve = (snap.local_reserve_ammo != u16::MAX).then_some(snap.local_reserve_ammo);
                    let keep_phase = self.predicted.reload > snap.ack_input_seq
                        || (self.predicted.local_reload && lf.reload.is_some());
                    if !keep_phase {
                        self.predicted.local_reload = false;
                    }
                    self.game.player.refresh_kit();
                    let ammo = self.predicted.display_ammo(&snap, wk);
                    if !keep_phase {
                        if wk.magazine_fed() {
                            self.game.player.carbine.set_rounds(ammo);
                            self.game.player.carbine.set_reserve(reserve);
                            if let Some(fm) = fire_mode_from_u8(snap.local_fire_mode) {
                                self.game.player.carbine.set_fire_mode(fm);
                            }
                        } else if wk == WeaponKind::Shotgun {
                            self.game.player.shotgun.set_rounds(ammo);
                            self.game.player.shotgun.set_reserve(reserve);
                        }
                        if wk == WeaponKind::Crossbow {
                            let cb = &mut self.game.player.crossbow;
                            cb.rounds = ammo;
                            cb.reserve = reserve;
                            cb.sync_reload(lf.reload);
                        }
                        if let Some(fm) = fire_mode_from_u8(snap.local_fire_mode) {
                            let p = &mut self.game.player;
                            if wk == WeaponKind::Shotgun {
                                p.shotgun.fire_control.set_mode(fm, p.shotgun.settings);
                            }
                            if wk == WeaponKind::Crossbow {
                                p.crossbow.fire_control.set_mode(fm, p.crossbow.settings);
                            }
                        }
                        if now_clock >= self.predicted.melee_until {
                            self.game.player.dagger = lf.dagger;
                            self.game.player.spear = lf.melee;
                            self.game.player.dagger_throw = lf.melee;
                        }
                        if wk.magazine_fed() {
                            self.game.player.carbine.sync_action(lf.reload, lf.single_load, lf.bolt);
                        } else if wk == WeaponKind::Shotgun {
                            self.game.player.shotgun.sync_reload(lf.reload);
                        }
                    }
                } else {
                    self.game.player.weapon = None;
                }
            }
        }

        // Process reliable events (audio + muzzle flash + casings + recoil + kill feed + popups + wall destruction)
        let listener = if self.init.spectator {
            self.camera.offset + vec2(WIDTH, HEIGHT) * 0.5
        } else {
            self.local_pred_pos
        };
        let lethal = lethal_damage_ids(&events);
        for ev in events {
            match ev.kind {
                NetEventKind::TileDestroyed { x, y } => {
                    if let Some(b) = self.game.battle.as_mut() {
                        let tile = ivec2(i32::from(x), i32::from(y));
                        {
                            audio.exercise(&b.board,listener,SoundEvent::new(None,crate::editor::board::center(tile),SoundKind::Crate),self.camera);
                        }
                        b.board.set_cell(tile, CellKind::Floor);
                        if tile.x >= 0 && tile.y >= 0 && (tile.x as usize) < SIDE && (tile.y as usize) < SIDE {
                            b.obstacle_hp[tile.y as usize * SIDE + tile.x as usize] = 0;
                        }
                        b.board_version = b.board_version.wrapping_add(1);
                    }
                }
                NetEventKind::Kill {
                    killer,
                    victim,
                    cause_tag,
                    cause_sub,
                    time,
                } => {
                    if let Some(b) = self.game.battle.as_mut() {
                        b.kill_feed.push(KillEvent {
                            killer: usize::from(killer),
                            victim: usize::from(victim),
                            cause: kill_cause_from_u8(cause_tag, cause_sub),
                            time,
                        });
                        if b.kill_feed.len() > 24 {
                            b.kill_feed.remove(0);
                        }
                    }
                    if killer != u8::MAX && killer == ls && victim != ls {
                        self.local_kills = self.local_kills.saturating_add(1);
                        let cue = self.game.confirm_hit(Some((
                            KillVictim::Fighter(usize::from(victim)), self.local_kills,
                        )));
                        audio.play_cue(cue, listener, now_clock);
                    }
                    if victim == ls {
                        self.game.reset_kill_streak();
                        audio.play_cue(SoundCue::PlayerHurt, listener, now_clock);
                    }
                }
                NetEventKind::Damage {
                    attacker,
                    target,
                    units,
                } => {
                    if let Some(tf) = self.fighters.get(usize::from(target)).and_then(|s| s.as_ref())
                    {
                        self.game.damage_popups.push(DamagePopup {
                            origin: tf.render_pos - Vec2::Y * 18.0,
                            amount: units.min(u32::from(u16::MAX)) as u16,
                            age: 0.0,
                            velocity: vec2(0.0, -24.0),
                        });
                    }
                    // Keep the damage popup but play only the subsequent kill confirmation.
                    if lethal.contains(&ev.id) {
                        continue;
                    }
                    if attacker == ls && target != ls {
                        audio.play_cue(self.game.confirm_hit(None), listener, now_clock);
                    } else if target == ls {
                        if attacker != ls
                            && let Some(af) = self
                                .fighters
                                .get(usize::from(attacker))
                                .and_then(|s| s.as_ref())
                            && af.last.hp > 0.0
                        {
                            self.game.last_hit_from = Some((af.render_pos, self.game.time));
                        }
                        self.local_hurt_flash = 0.16;
                        audio.play_cue(SoundCue::PlayerHurt, listener, now_clock);
                    }
                }
                NetEventKind::Hidden => continue,
                NetEventKind::Shot {
                    tick,
                    shot_id,
                    slot,
                    weapon,
                    x,
                    y,
                } => {
                    let w = weapon_from_u8(weapon);
                    let _ = (x, y);
                    if slot == ls && !self.init.spectator {
                        // The counter also covers missing events. Never play a backlog
                        // or a delayed echo after release. Only fill a fresh gap while held.
                        let fresh = shot_id == snap.local_shots
                            && snap.tick.saturating_sub(snap.local_motion.last_shot_tick) <= 2
                            && now_clock - self.snapshot_clock < 0.2;
                        if !self.predicted.confirm(shot_id, w) && fresh && self.prev_fire_down
                            && self.predicted.last_feedback.is_none_or(|t| now_clock - t > self.predicted.interval + 0.05)
                            && self.game.player.weapon == Some(w) && !self.game.player.is_switching()
                        {
                            self.predicted.observe_unpredicted(w, now_clock);
                            self.predicted.last_feedback = Some(now_clock);
                            self.shot_feedback(w);
                            play_local_shot(
                                audio,
                                w,
                                self.game.player.loadout.active_attachments().is_suppressed(),
                                listener,
                                now_clock,
                            );
                        }
                    } else {
                        if snap.tick.saturating_sub(tick) > 6 { continue; }
                        // Spawn muzzle flash + shell casing on visible rivals too!
                        if let Some(rf) = self.fighters.get(usize::from(slot)).and_then(|s| s.as_ref()) {
                            let aim = rf.aim;
                            let facing_left = aim.x < 0.0;
                            let skin = self
                                .game
                                .battle
                                .as_ref()
                                .map_or(HeroSkin::Default, |b| b.skin_of(usize::from(slot)));
                            let anchor =
                                (rf.render_pos - Vec2::Y * (GRIP_HEIGHT + rf.last.lift)).round();
                            if w.magazine_fed()
                                || matches!(w, WeaponKind::Shotgun | WeaponKind::Crossbow)
                            {
                                let pose = crate::weapon::HeldPose {
                                    offset: vec2(rf.last.pose[0], rf.last.pose[1]),
                                    direction: vec2(rf.last.pose[2], rf.last.pose[3]),
                                };
                                let kit = rf.last.held_attachments;
                                let origin = crate::carbine::aligned_grip(
                                    anchor,
                                    skin,
                                    facing_left,
                                    w,
                                    kit,
                                    pose,
                                );
                                let shot_origin = ShotOrigin::fitted(
                                    w,
                                    origin,
                                    pose,
                                    facing_left,
                                    rf.last.lift + GRIP_HEIGHT,
                                    kit,
                                )
                                .with_flash(
                                    self.game.player.gun_for(w).map_or(1., |s| s[Field::Flash]),
                                );
                                if w == WeaponKind::Crossbow {
                                    self.game.carbine_effects.flash_only(&shot_origin);
                                } else {
                                    self.game.carbine_effects.spawn_shot_visuals(shot_origin);
                                }
                            }
                        }
                        // Remote shots are spatialized once from the same event as the HUD.
                    }
                }
                NetEventKind::Mechanical {
                    tick,
                    slot,
                    weapon,
                    at,
                    cue,
                } => {
                    use crate::editor::combat::WeaponCue;
                    let pos = Vec2::from_array(at);
                    if slot == ls && !self.init.spectator && (snap.tick.saturating_sub(tick) > 12
                        || self.predicted.echoed(cue, now_clock)) {
                        continue;
                    }
                    let event = cue.decode(weapon);
                    if slot == ls && matches!(event, WeaponCue::Action(SoundCue::SpearPickup)) {
                        audio.item();
                        continue;
                    }
                    if matches!(event, WeaponCue::Gun(CarbineSound::MagazineRelease))
                        && let Some(f) = self.fighters[slot as usize].as_ref()
                    {
                        let left = f.aim.x < 0.;
                        let skin = self
                            .game
                            .battle
                            .as_ref()
                            .map_or(HeroSkin::Default, |b| b.skin_of(slot as usize));
                        let height = f.last.lift + GRIP_HEIGHT;
                        let pose = if slot == ls {
                            self.game.player.weapon_pose(weapon)
                        } else {
                            crate::weapon::HeldPose { offset: vec2(f.last.pose[0], f.last.pose[1]), direction: vec2(f.last.pose[2], f.last.pose[3]) }
                        };
                        let kit = f.last.held_attachments;
                        let anchor = (f.render_pos - Vec2::Y * height).round();
                        let origin = crate::carbine::aligned_grip(anchor, skin, left, weapon, kit, pose);
                        self.game.carbine_effects
                            .drop_magazine_visuals(weapon, kit, origin, pose, left, height);
                    }
                    if slot == ls {
                        match event {
                            WeaponCue::Gun(sound) => {
                                audio.play_carbine(sound, Some(weapon), listener, now_clock)
                            }
                            WeaponCue::Action(sound) => audio.play_cue(sound, listener, now_clock),
                        }
                    } else {
                        if let Some(b) = &self.game.battle {
                            let e = SoundEvent::new(None, pos, SoundKind::Reload);
                            if let Some((apparent, _)) =
                                propagate_sound_on_board(&b.board, listener, e)
                            {
                                audio.play_rival(event, weapon, apparent, listener, now_clock);
                            }
                        }
                    }
                }
                NetEventKind::FragExplode { x, y } => {
                    let pos = vec2(x, y);
                    if let Some(b) = self.game.battle.as_mut() {
                        b.grenades.explosions.push(ExplosionBurst {
                            pos,
                            radius: 56.0,
                            remaining: 0.34,
                            max_duration: 0.34,
                        });
                    }
                    let prox = (1.0 - pos.distance(listener) / 240.0).clamp(0.0, 1.0);
                    if prox > 0.05 {
                        self.camera_shake.start(5.5 * prox, 0.24);
                    }
                    // Explosion audio is routed through the acoustic event.
                }
                NetEventKind::SmokeDeploy { x, y } => {
                    audio.play_cue(SoundCue::SmokeDeploy { pos: vec2(x, y) }, listener, now_clock);
                }
                NetEventKind::FireIgnite { x, y } => {
                    audio.play_cue(SoundCue::FireIgnite { pos: vec2(x, y) }, listener, now_clock);
                }
                NetEventKind::ThrowImpact { at, wall } => {
                    let pos = Vec2::from_array(at);
                    audio.play_cue(if wall { SoundCue::SpearWallHit { pos } }
                        else { SoundCue::SpearDrop { pos } }, listener, now_clock);
                }
                NetEventKind::GrenadeBounce { x, y } => {
                    audio.play_cue(
                        SoundCue::GrenadeBounce { pos: vec2(x, y) },
                        listener,
                        now_clock,
                    );
                }
                NetEventKind::GrenadeThrow { slot, .. } => {
                    if slot == ls {
                        audio.play_cue(SoundCue::GrenadeThrow, listener, now_clock);
                    }
                }
            }
        }

        self.predicted
            .sync_flights(&mut self.flights, &snap, self.init.spectator);
        self.snapshot_clock = now_clock;
        self.last_snapshot = Some(snap);
    }
}

// Presentation only. Each player has an independent, monotonic authoritative shot
// counter, including shots generated by a held trigger without a new press.
#[derive(Default)]
struct FirePrediction {
    control: Option<(WeaponKind, crate::gun_settings::FireControl)>,
    ready_at: f32,
    interval: f32,
    last_weapon: Option<WeaponKind>,
    interrupted_through: u32,
    confirmed: u32,
    selection: u32,
    reload: u32,
    local_reload: bool,
    last_feedback: Option<f32>,
    melee_until: f32,
    cues: std::collections::VecDeque<(crate::net::protocol::MechanicalCue, f32)>,
    pending: std::collections::VecDeque<(u32, u32, WeaponKind)>,
}

pub(crate) mod gun_input;
use gun_input::{GunFeedback, Trigger, submit_input};

impl FirePrediction {
    fn cue(&mut self, cue: crate::net::protocol::MechanicalCue, now: f32) {
        self.cues.retain(|(_, t)| now - *t < 0.75);
        self.cues.push_back((cue, now));
    }

    fn echoed(&mut self, cue: crate::net::protocol::MechanicalCue, now: f32) -> bool {
        if let Some(i) = self.cues.iter().position(|&(other, t)| other == cue && now - t < 0.75) {
            self.cues.remove(i);
            return true;
        }
        false
    }

    fn interrupt(&mut self) {
        self.control = None;
        // A delayed accepted shot must still consume its prediction. Once the
        // server has processed the interrupted input, retire only that prefix.
        if let Some(p) = self.pending.back() {
            self.interrupted_through = p.1;
        }
    }

    fn trigger(&mut self, seq: u32, now: f32, w: WeaponKind,
               mode: crate::gun_settings::FireMode, settings: crate::gun_settings::GunSettings,
               ammo: u16, held: bool, pressed: bool) -> bool {
        use crate::gun_settings::FireControl;
        if self.control.as_ref().is_none_or(|(weapon, fc)| *weapon != w || fc.mode() != Some(mode)) {
            if self.last_weapon != Some(w) {
                self.ready_at = now;
                self.last_weapon = Some(w);
            }
            self.control = Some((w, FireControl::new(mode, settings)));
        }
        let fc = &mut self.control.as_mut().unwrap().1;
        // The shadow magazine already includes the speculative debit.
        let rounds = ammo;
        if rounds == 0 {
            fc.cancel_burst();
            return false;
        }
        // Use the same render timestamp precision at both boundaries so a
        // whole missed tick cannot round down into a sub-tick carry.
        const TIME_EPS: f32 = 0.00001;
        if now + TIME_EPS < self.ready_at || fc.mode() != Some(mode) || !fc.wants_shot(held, pressed) {
            return false;
        }
        let gap = fc.after_shot(mode, settings, (rounds - 1).min(255) as u8);
        self.interval = crate::gun_settings::ShotClock::fixed_interval(gap);
        // Only carry sub-tick render jitter. Never repay missed simulation ticks.
        let late = (now - self.ready_at).max(0.);
        let carry = held && !pressed && late + TIME_EPS < crate::net::protocol::SIM_STEP;
        self.ready_at = now + self.interval - if carry { late } else { 0. };
        self.last_feedback = Some(now);
        self.pending.push_back((self.confirmed + self.pending.len() as u32 + 1, seq, w));
        true
    }

    fn observe_unpredicted(&mut self, w: WeaponKind, server_time: f32) {
        // An authoritative shot filled a gap. Do not immediately speculate again
        // while the server is still cooling down after that same shot.
        if self.last_weapon == Some(w) {
            self.ready_at = self.ready_at.max(server_time + self.interval);
        }
    }

    fn confirm(&mut self, id: u32, w: WeaponKind) -> bool {
        if id <= self.confirmed {
            return true;
        }
        // Rejected old weapon and accepted new weapon may be acknowledged in
        // one snapshot. The old speculative ID then belongs to the new weapon.
        if let Some(index) = self.pending.iter().position(|p| p.0 == id) {
            if self.pending[index].2 == w {
                return true;
            }
            if self.pending[index].1 <= self.interrupted_through
                && self.pending.get(index + 1).is_some_and(|p| p.2 == w)
            {
                self.pending.remove(index);
                self.pending[index].0 = id;
                return true;
            }
        }
        false
    }

    fn reconcile(&mut self, count: u32, ack: u32) {
        if count < self.confirmed { return; }
        self.confirmed = count;
        if ack >= self.selection { self.selection = 0; }
        if ack >= self.reload { self.reload = 0; }
        self.pending.retain(|p| p.0 > count);
        // Allow a few server ticks for fire cadence rounding and reordered inputs.
        let rejected = |seq| (seq <= self.interrupted_through && seq <= ack)
            || ack.saturating_sub(seq) > 5;
        while self.pending.front().is_some_and(|p| rejected(p.1)) {
            self.pending.pop_front();
            if self.pending.is_empty() {
                self.control = None;
                self.ready_at = 0.;
            }
        }
        for (index, p) in self.pending.iter_mut().enumerate() {
            p.0 = count + index as u32 + 1;
        }
    }
}

fn play_local_shot(
    audio: &mut GameAudio,
    w: WeaponKind,
    suppressed: bool,
    listener: Vec2,
    now: f32,
) {
    match w {
        WeaponKind::Shotgun => audio.play_cue(
            if suppressed {
                SoundCue::SuppressedShotgunBlast
            } else {
                SoundCue::ShotgunBlast
            },
            listener,
            now,
        ),
        WeaponKind::Crossbow => audio.play_cue(SoundCue::CrossbowFire, listener, now),
        _ => audio.play_carbine(
            if suppressed {
                CarbineSound::SuppressedShot
            } else {
                CarbineSound::Shot
            },
            Some(w),
            listener,
            now,
        ),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct OnlineMatchRecord {
    pub won: bool,
    pub kills: u32,
    pub deaths: u32,
    pub damage: u32,
}

fn training_template_board() -> &'static Board {
    static BOARD: std::sync::OnceLock<Board> = std::sync::OnceLock::new();
    BOARD.get_or_init(|| {
        let mut b = crate::editor::combat::facility::setup().board;
        b.observation_windows = true;
        b
    })
}

pub enum OnlineOutcome {
    Stay,
    ExitToMainMenu,
}

mod room_page;
use room_page::RoomPage;
use crate::net::directory::Status;

pub struct OnlineController {
    lan: Option<crate::net::lan::Lan>,
    client: Option<NetClient>,
    loading_match: Option<u64>,
    pub server_addr_text: String,
    pub nickname_text: String,
    pub room_code_text: String,
    pub selected_skin: HeroSkin,
    pub room_config: RoomConfig,
    pub selected_bot_preset: u8,
    editing: TextField,
    hover: UiHoverTracker,
    preview_anim: HeroAnimation,
    preview_random_points: Vec<IVec2>,
    preview_board: Option<(u64, usize, Board, Vec<IVec2>)>,
    map_editor: Option<Box<crate::editor::Editor>>,
    preset: usize,
    match_state: Option<OnlineMatchState>,
    browser_page: RoomPage,
    pub drawer:bool,seats_open:bool,seat_scroll:usize,copied_until:f32,kick_confirm:Option<(u8,f32)>,
    mode_picker_open: bool,
    map_picker_open: bool,
    pending_survival_map: Option<crate::editor::ruins::Ruin>,
    pending_code:Option<(String,f32)>,
    pending_match_record: Option<OnlineMatchRecord>,
    recorded_match_id: u64,
    open_character_requested: bool,
    unready_flash_until: f32,
    profile_diff_open: bool,
    leave_confirm_until: f32,
    was_in_room: bool,
    esc_consumed: bool,
    submitted_field: TextField,
    room_toast: Option<(String, f32, ToastTone)>,
}

impl OnlineController {
    pub fn take_match_record(&mut self) -> Option<OnlineMatchRecord> {
        self.pending_match_record.take()
    }

    pub fn take_open_character(&mut self) -> bool {
        std::mem::take(&mut self.open_character_requested)
    }

    pub fn apply_persisted_identity(&mut self, nickname: &str, skin: HeroSkin, server_addr: &str) {
        if !nickname.trim().is_empty() {
            self.nickname_text = sanitize_nickname(nickname);
        }
        self.selected_skin = skin;
        if !server_addr.trim().is_empty() {
            self.server_addr_text = server_addr.trim().to_owned();
        }
    }

    pub fn is_host(&self) -> bool {
        self.client
            .as_ref()
            .and_then(|c| c.lobby.as_ref())
            .is_some_and(|l| l.is_host)
    }

    pub fn request_host_return_lobby(&mut self) {
        if let Some(c) = &self.client {
            c.host_return_lobby();
        }
    }

    pub fn draw_host_return_overlay(
        &mut self,
        pointer: Vec2,
        now: f32,
        lang: Language,
        audio: &mut GameAudio,
    ) {
        let is_host = self.is_host();
        let Some(ms) = self.match_state.as_mut() else {
            return;
        };
        if !ms.pause_open || !is_host {
            return;
        }
        let click = is_mouse_button_pressed(MouseButton::Left);
        let ret_r = Rect::new(172.0, 228.0, 136.0, 20.0);
        let (hr, sfx) = rpg_button(
            ret_r,
            lang.text("Return to Room", "返回房间"),
            ButtonStyle::Primary,
            false,
            pointer,
            click,
            &mut self.hover,
            9405,
        );
        if let Some(s) = sfx {
            audio.play_ui_sfx(s, now);
        }
        if hr {
            ms.pause_open = false;
            if let Some(c) = &self.client {
                c.host_return_lobby();
            }
        }
    }

    pub fn in_lobby(&self) -> bool {
        self.match_state.is_none()
    }
    pub fn poll_overlay(&mut self) {
        // Poll network
        if let Some(c) = self.client.as_mut() {
            c.poll();
        }
        if let Some(lan) = &mut self.lan
            && let Err(reason) = lan.update(&mut self.client)
        {
            lan.cancel(&mut self.client, &reason);
            self.match_state = None;
            self.map_editor = None;
        }
    }
    pub fn paused(&self) -> bool {
        self.match_state.as_ref().is_some_and(|m| m.pause_open)
    }
    pub fn resume(&mut self) {
        if let Some(m) = self.match_state.as_mut() {
            m.pause_open = false;
        }
    }
    fn upload_setup(&mut self, setup: Setup) {
        let (side, cells) = crate::net::protocol::encode_board_rle(&setup.board);
        let spawns = setup
            .slots
            .iter()
            .filter(|s| s.role != Role::Empty)
            .map(|s| (s.tile.x as i16, s.tile.y as i16))
            .collect();
        let map = crate::net::protocol::CustomMap {
            deployment: Some(crate::net::protocol::Deployment {
                config: RoomConfig {
                    survival: false,
                    control_point: setup.rules.play_mode == PlayMode::ControlPoint,
                    seed: setup.seed,
                    team_preset: crate::net::protocol::team_preset_to_u8(setup.rules.team_preset),
                    target_kills: setup.config.target_kills,
                    crate_interval: setup.config.crate_interval,
                    crate_count: setup.config.crate_count,
                    fog_of_war: setup.fog_of_war,
                    map_players: setup.rules.spawn_point_count,
                },
                zone_count: setup.rules.zone_count,
                throwable: setup.rules.human_throwable,
                crate_pool: setup.config.crate_pool,
                positions: setup.slots.iter().enumerate().filter(|(_, s)| s.role != Role::Empty)
                    .map(|(i, s)| (s.weapon, s.armor, setup.rules.teams[i])).collect(),
            }),
            side,
            cells,
            spawns,
        };
        if let Some(c) = self.client.as_mut() {
            if map.decode().is_some() {
                c.send(&crate::net::protocol::ClientPacket::HostSetCustomMap(map));
                c.last_error = None;
            } else {
                c.last_error = Some("检查地图连通性、出生点与对战可用装备".into());
            }
        }
    }
    pub fn new(initial_skin: HeroSkin) -> Self {
        let default_nick = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .map(|s| sanitize_nickname(&s))
            .unwrap_or_else(|_| "Player".to_owned());
        Self {
            lan: None,
            client: None,
            loading_match: None,
            server_addr_text: DEFAULT_SERVER_ADDR.to_owned(),
            nickname_text: default_nick,
            room_code_text: String::new(),
            selected_skin: initial_skin,
            room_config: RoomConfig::default(),
            selected_bot_preset: 1 % (bot_preset_count().max(1) as u8),
            editing: TextField::None,
            hover: UiHoverTracker::default(),
            preview_anim: HeroAnimation::default(),
            preview_random_points: Vec::new(),
            preview_board: None,
            map_editor: None,
            preset: 0,
            match_state: None,
            browser_page: RoomPage::default(),drawer:false,seats_open:false,seat_scroll:0,copied_until:0.,kick_confirm:None,mode_picker_open:false,map_picker_open:false,pending_survival_map:None,pending_code:None,
            pending_match_record: None,
            recorded_match_id: 0,
            open_character_requested: false,
            unready_flash_until: 0.0,
            profile_diff_open: false,
            leave_confirm_until: 0.0,
            was_in_room: false,
            esc_consumed: false,
            submitted_field: TextField::None,
            room_toast: None,
        }
    }

    pub fn editing_text(&self) -> bool {
        self.editing != TextField::None
    }

    pub fn lobby_status(&mut self) -> String {
        if self.client.is_none() {
            self.reconnect();
        }
        if let Some(c) = self.client.as_mut() {
            c.poll();
            if c.connected {
                return format!(
                    "已连接  {} ms  ·  {} 间  {}",
                    c.ping_ms,
                    c.rooms.len(),
                    c.rooms.first().map_or("", |r| r.code.as_str())
                );
            }
        }
        "未连接  ·  可在列表设置地址".into()
    }
    pub fn quick_join(&mut self,local:bool,skin:HeroSkin,code:String){
        if local{self.enter_lan(skin);self.pending_code=Some((code,5.));self.lan.as_mut().unwrap().scan(true);}
        else{self.enter(skin);self.room_code_text=code.clone();if let Some(c)=&mut self.client{c.join_room(code,sanitize_nickname(&self.nickname_text),skin_to_u8(skin));}}
    }
    pub fn set_pending_survival_map(&mut self, map: Option<crate::editor::ruins::Ruin>) {
        self.pending_survival_map = map;
    }
    pub fn quick_with_config(&mut self, local: bool, skin: HeroSkin, config: RoomConfig) {
        self.room_config = config;
        if local {
            self.enter_lan(skin);
            let lan = self.lan.as_mut().unwrap();
            lan.config = config;
            match lan.host(skin_to_u8(skin)) {
                Ok(c) => self.client = Some(c),
                Err(e) => lan.message = e,
            }
        } else {
            self.enter(skin);
            if let Some(c) = self.client.as_mut() {
                c.create_room(
                    sanitize_nickname(&self.nickname_text),
                    skin_to_u8(skin),
                    self.room_config,
                );
            }
        }
    }
    pub fn quick(&mut self, local: bool, skin: HeroSkin) {
        self.quick_with_config(local, skin, self.room_config);
    }
    pub fn enter(&mut self, skin: HeroSkin) {
        self.selected_skin = skin;
        self.editing = TextField::None;
        if self.client.is_none() {
            self.reconnect();
        } else if let Some(c) = &mut self.client {
            c.request_room_list();
        }
    }

    pub fn enter_with_config(&mut self, skin: HeroSkin, config: RoomConfig) {
        self.room_config = config;
        self.enter(skin);
    }

    pub fn enter_lan(&mut self, skin: HeroSkin) {
        self.leave_all();
        self.selected_skin = skin;
        let mut lan=crate::net::lan::Lan::new();lan.nickname=sanitize_nickname(&self.nickname_text);self.lan=Some(lan);
    }

    pub fn enter_lan_with_config(&mut self, skin: HeroSkin, config: RoomConfig) {
        self.room_config = config;
        self.enter_lan(skin);
        if let Some(lan) = &mut self.lan {
            lan.config = config;
        }
    }

    pub fn leave_all(&mut self) {
        self.pending_code = None;
        self.drawer = false;
        self.mode_picker_open = false;
        self.seats_open = false;
        self.seat_scroll = 0;
        self.kick_confirm = None;
        self.profile_diff_open = false;
        self.leave_confirm_until = 0.0;
        self.was_in_room = false;
        self.esc_consumed = false;
        self.submitted_field = TextField::None;
        self.room_toast = None;
        if let Some(c) = self.client.as_mut() {
            c.leave_room();
        }
        self.client = None;
        self.loading_match = None;
        self.browser_page = RoomPage::default();
        self.lan = None;
        self.map_editor = None;
        self.match_state = None;
        self.editing = TextField::None;
    }

    fn reconnect(&mut self) {
        if let Some(mut c) = self.client.take() {
            c.leave_room();
        }
        self.browser_page = RoomPage::default();
        match NetClient::connect(&self.server_addr_text) {
            Ok(c) => self.client = Some(c),
            Err(_) => self.browser_page.invalid = true,
        }
    }

    fn handle_text_input(&mut self) {
        if self.editing == TextField::None {
            return;
        }
        let active_field = self.editing;
        let target = match active_field {
            TextField::LanAddr => &mut self.lan.as_mut().unwrap().input,
            TextField::ServerAddr => &mut self.server_addr_text,
            TextField::RoomCode => &mut self.room_code_text,
            TextField::None => return,
        };
        let max_len = match active_field {
            TextField::LanAddr => 21,
            TextField::ServerAddr => 36,
            TextField::RoomCode => 4,
            TextField::None => 0,
        };
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        if ctrl && is_key_pressed(KeyCode::V) {
            if let Some(clip) = macroquad::miniquad::window::clipboard_get() {
                for ch in clip.chars() {
                    if target.chars().count() >= max_len {
                        break;
                    }
                    match active_field {
                        TextField::RoomCode if ch.is_ascii_alphanumeric() => {
                            target.push(ch.to_ascii_uppercase());
                        }
                        TextField::LanAddr if ch.is_ascii_digit() || matches!(ch, '.' | ':') => {
                            target.push(ch);
                        }
                        TextField::ServerAddr if ch.is_ascii_graphic() => target.push(ch),
                        _ => {}
                    }
                }
            }
        }
        while let Some(ch) = get_char_pressed() {
            if ctrl {
                continue;
            }
            if ch == '\x08' {
                continue;
            } else if ch == '\r' || ch == '\n' {
                self.submitted_field = active_field;
                self.editing = TextField::None;
                return;
            } else if !ch.is_control() && target.chars().count() < max_len {
                match active_field {
                    TextField::RoomCode => {
                        if ch.is_ascii_alphanumeric() {
                            target.push(ch.to_ascii_uppercase());
                        }
                    }
                    TextField::LanAddr => {
                        if ch.is_ascii_digit() || matches!(ch, '.' | ':') { target.push(ch); }
                    }
                    TextField::ServerAddr => {
                        if ch.is_ascii_graphic() {
                            target.push(ch);
                        }
                    }
                    TextField::None => {}
                }
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            target.pop();
        }
        if is_key_pressed(KeyCode::Enter) {
            self.submitted_field = active_field;
            self.editing = TextField::None;
        } else if is_key_pressed(KeyCode::Escape) {
            self.editing = TextField::None;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_and_draw(
        &mut self,
        pointer: Vec2,
        dt: f32,
        now: f32,
        settings: &AppSettings,
        hero: &HeroArt,
        weapons: &WeaponSprites,
        gear: &GearSprites,
        tuning: Tuning,
        targets: TargetSettings,
        profiles: &WeaponProfiles,
        fog_renderer: &mut crate::view::FogRenderer,
        audio: &mut GameAudio,
        canvas_camera: &mut Camera2D,
        base_zoom: Vec2,
        canvas_center: Vec2,
    ) -> OnlineOutcome {
        self.hover.begin_frame();
        self.preview_anim.advance(dt, false, false, false);

        let _local = crate::profile::enter(Some(std::sync::Arc::new(crate::profile::Profile {
            attachments: crate::attachments::AttachmentProfiles::local(),
            guards: crate::profile::local(),
            tuning,
            weapons: profiles.clone(),
            targets,
            combat: crate::balance::combat_balance(),
        })));
        self.poll_overlay();
        if let Some((code,timeout))=&mut self.pending_code && let Some(lan)=&mut self.lan{
            *timeout-=dt;
            if let Some(entry)=lan.rooms.iter().find(|r|r.code==*code).cloned(){
                match lan.join(&entry,skin_to_u8(self.selected_skin)){Ok(c)=>self.client=Some(c),Err(e)=>lan.message=e}
                self.pending_code=None;
            }else if *timeout<=0.{lan.message="未发现该房间".into();self.pending_code=None;}
        }
        let remote = self
            .client
            .as_ref()
            .and_then(|c| c.download.profile.clone());
        let _remote = remote
            .as_ref()
            .map(|p| crate::profile::enter(Some(p.clone())));
        let (tuning, targets, profiles) =
            remote.as_ref().map_or((tuning, targets, profiles), |p| {
                (p.tuning, p.targets, &p.weapons)
            });
        if let Some(c) = self.client.as_mut() {
            if !c.connected && (c.lobby.is_some() || self.match_state.is_some()) {
                c.leave_room();
                self.match_state = None;
                self.map_editor = None;
                c.last_error = Some("连接超时，请重新连接".into());
            }
            if let Some(init) = &c.pending_match_start
                && (remote.is_none() || self.loading_match != Some(init.match_id))
            {
                if remote.is_some() {
                    self.loading_match = Some(init.match_id);
                }
                set_camera(canvas_camera);
                clear_background(SURFACE_0);
                let msg = if remote.is_some() {
                    settings.language.text("Initializing map...", "正在初始化地图…")
                } else {
                    settings.language.text("Syncing host profile...", "正在同步房主配置…")
                };
                draw_flat_panel(Rect::new(142., 106., 196., 54.), SURFACE_1, BORDER_SUBTLE);
                label_shadow(msg, 158., 118., 0.85, ACCENT_GOLD);
                draw_rectangle(158., 142., 164., 3., SURFACE_0);
                draw_rectangle(158., 142., (82. + 58. * (now * 5.).sin()).clamp(12., 164.), 3., ACCENT_GOLD);
                self.hover.end_frame();
                return OnlineOutcome::Stay;
            }
            if remote.is_some()
                && let Some(init) = c.pending_match_start.take()
            {
                self.editing = TextField::None;
                self.map_editor = None;
                self.match_state =
                    Some(OnlineMatchState::from_init(init, tuning, targets, profiles));
            }
            if c.pending_return_lobby {
                c.pending_return_lobby = false;
                self.match_state = None;
            }
            if let (Some(ms), Some(snap)) = (self.match_state.as_mut(), c.latest_snapshot.clone()) {
                let events = c.take_events();
                let is_newer = ms
                    .last_snapshot
                    .as_ref()
                    .is_none_or(|prev| snap.tick > prev.tick);
                if is_newer || !events.is_empty() {
                    ms.apply_snapshot(snap, events, audio, now);
                }
            }
        }

        let outcome = if self.match_state.is_some() {
            self.update_and_draw_match(
                pointer,
                dt,
                now,
                settings,
                hero,
                weapons,
                gear,
                fog_renderer,
                audio,
                canvas_camera,
                base_zoom,
                canvas_center,
            )
        } else {
            canvas_camera.zoom = base_zoom;
            canvas_camera.target = canvas_center;
            canvas_camera.rotation = 0.0;
            set_camera(canvas_camera);
            show_mouse(true);
            self.esc_consumed = self.editing != TextField::None && is_key_pressed(KeyCode::Escape);
            self.submitted_field = TextField::None;
            self.handle_text_input();

            let in_room = self.client.as_ref().is_some_and(|c| c.lobby.is_some());
            if in_room {
                self.browser_page = RoomPage::default();
            } else {
                if self.was_in_room {
                    self.drawer = false;
                    self.mode_picker_open = false;
                    self.seats_open = false;
                    self.profile_diff_open = false;
                    self.leave_confirm_until = 0.0;
                    self.room_toast = None;
                }
                self.map_editor = None;
            }
            self.was_in_room = in_room;
            if let Some(editor) = self.map_editor.as_mut() {
                let action = editor.update(pointer, &tuning, profiles);
                editor.draw(pointer, settings.language, weapons, &tuning, profiles);
                label_shadow(settings.language.text("Start -> Apply to room","开始对局 -> 应用到联机房间"), 155., 2., 0.52, GOLD);
                match action {
                    crate::editor::Action::Start(setup) => {
                        self.upload_setup(setup);
                        self.map_editor = None;
                    }
                    crate::editor::Action::Menu | crate::editor::Action::Training => {
                        self.map_editor = None
                    }
                    _ => {}
                }
                OnlineOutcome::Stay
            } else if in_room {
                self.draw_room_lobby(pointer, now, settings.language, hero, audio)
            } else if self.lan.is_some() {
                self.draw_lan(pointer, now, audio,settings.language)
            } else {
                self.draw_browser(pointer, now, settings.language, hero, audio)
            }
        };
        self.hover.end_frame();
        outcome
    }

    fn draw_browser(
        &mut self,
        pointer: Vec2,
        now: f32,
        lang: Language,
        _hero: &HeroArt,
        audio: &mut GameAudio,
    ) -> OnlineOutcome {
        let click = is_mouse_button_pressed(MouseButton::Left);
        let submitted = std::mem::replace(&mut self.submitted_field, TextField::None);
        if is_key_pressed(KeyCode::Escape) && self.editing == TextField::None && !self.esc_consumed {
            audio.play_ui_sfx(UiSfx::Cancel, now);
            return OnlineOutcome::ExitToMainMenu;
        }
        if click && room_page::LOCAL.contains(pointer){self.room_code_text.clear();self.enter_lan(self.selected_skin);return OnlineOutcome::Stay}
        // Never let a room action target the previous address after editing.
        if self.client.as_ref().is_some_and(|c| c.server_label != self.server_addr_text.trim()) {
            if let Some(mut c) = self.client.take() {
                c.leave_room();
            }
            self.browser_page = RoomPage::default();
        }
        let busy = self.client.as_ref().is_some_and(NetClient::entering_room);
        let status = self.client.as_ref().map_or(Status::Offline, NetClient::directory_status);
        room_page::browser_frame(lang,false,pointer,now);
        let panel=Rect::new(0.,4.,480.,262.);
        let (connected, ping_ms) = self
            .client
            .as_ref()
            .map_or((false, 0), |c| (c.connected, c.ping_ms));
        let status_txt = if connected {
            if ping_ms>0{format!("{} · {ping_ms} ms",lang.text("Online","已连接"))}else{lang.text("Online · RTT --","已连接 · 延迟 --").into()}
        } else {
            if self.browser_page.invalid { lang.text("Invalid address","服务器地址无效") }
            else if self.client.is_none() { lang.text("Click Connect","请点击连接") }
            else if status == Status::Offline { lang.text("Retrying...","连接超时，正在重试") }
            else { lang.text("Connecting...","连接服务器中...") }.to_owned()
        };
        let status_col = if connected { SEMANTIC_OK } else { SEMANTIC_DANGER };
        let sw = width(&status_txt, 0.62);
        label_shadow(
            &status_txt,
            room_page::REFRESH.x - sw - 9.0,
            panel.y + 11.0,
            0.62,
            status_col,
        );

        let back_r=room_page::BACK;
        let (hit_back, sfx) = rpg_button(
            back_r,
            lang.text("  Lobby", "  返回"),
            ButtonStyle::Ghost,
            false,
            pointer,
            click,
            &mut self.hover,
            9001,
        );
        draw_micro_icon(
            MicroIcon::ChevronLeft,
            vec2(back_r.x + 8.0, back_r.center().y),
            if back_r.contains(pointer) { ACCENT_GOLD } else { TEXT_PRIMARY },
        );
        if let Some(s) = sfx {
            audio.play_ui_sfx(s, now);
        }
        if hit_back {
            return OnlineOutcome::ExitToMainMenu;
        }
        let lx = 302.;
        let lw = 160.;
        // Server input (duplicate nickname & skin picker removed — configured in Lobby/Hero!)
        label(lang.text("Server (UDP)", "服务器地址 (UDP)"), lx, panel.y + 40.0, 0.62, TEXT_SECONDARY);
        let srv_box = Rect::new(lx, panel.y + 54.0, 116.0, 19.0);
        let code_box = Rect::new(lx, panel.y + 101.0, 96.0, 19.0);
        if click {
            if srv_box.contains(pointer) {
                self.editing = TextField::ServerAddr;
            } else if code_box.contains(pointer) {
                self.editing = TextField::RoomCode;
            } else {
                self.editing = TextField::None;
            }
        }
        draw_text_input_box(srv_box, &self.server_addr_text, self.editing == TextField::ServerAddr, now);
        let conn_btn = Rect::new(srv_box.right() + 4.0, srv_box.y, 40.0, 19.0);
        let (hit_conn, _) = rpg_button(conn_btn, lang.text("Connect", "连接"), ButtonStyle::Primary, false, pointer, click, &mut self.hover, 9002);
        if hit_conn || submitted == TextField::ServerAddr {
            self.editing = TextField::None;
            self.reconnect();
            audio.play_ui_sfx(UiSfx::Click, now);
        }

        draw_accent_divider(lx, panel.y + 80.0, lw, BORDER_SUBTLE);

        // Join by room code
        label(lang.text("Quick join · 4 characters", "快速加入 · 四位房号"), lx, panel.y + 87.0, 0.62, TEXT_SECONDARY);
        draw_text_input_box(code_box, &self.room_code_text, self.editing == TextField::RoomCode, now);
        let join_r = Rect::new(code_box.right() + 4.0, code_box.y, 60.0, 19.0);
        let can_join_code = !busy && self.client.is_some() && self.room_code_text.trim().len() == 4;
        let (hit_join, sfx) = rpg_button(
            join_r,
            lang.text("Join", "加入"),
            if can_join_code { ButtonStyle::Primary } else { ButtonStyle::Disabled },
            false,
            pointer,
            click,
            &mut self.hover,
            9006,
        );
        if let Some(s) = sfx {
            audio.play_ui_sfx(s, now);
        }
        if (hit_join || submitted == TextField::RoomCode) && can_join_code {
            self.editing = TextField::None;
            let code = sanitize_room_code(&self.room_code_text);
            let nick = sanitize_nickname(&self.nickname_text);
            let skin = skin_to_u8(self.selected_skin);
            if let Some(c) = self.client.as_mut() {
                c.join_room(code, nick, skin);
            }
        }

        draw_accent_divider(lx, panel.y + 127.0, lw, BORDER_SUBTLE);
        let char_link_r = Rect::new(lx, panel.y + 134.0, lw, 18.0);
        let (hit_char, _) = rpg_button(
            char_link_r,
            lang.text("Hero & Nickname >", "编辑昵称与形象 >"),
            ButtonStyle::Ghost,
            false,
            pointer,
            click,
            &mut self.hover,
            9010,
        );
        if hit_char {
            self.open_character_requested = true;
            audio.play_ui_sfx(UiSfx::Click, now);
        }

        // Create room button (strictly aligned with lan_page CTA: 302, 216, 160, 26)
        let create_r = Rect::new(302.0, 216.0, 160.0, 26.0);
        let can_create = !busy && connected;
        let (hit_create, sfx) = rpg_button(
            create_r,
            lang.text("CREATE ROOM", "创建开黑房间"),
            if can_create { ButtonStyle::Hero } else { ButtonStyle::Disabled },
            false,
            pointer,
            click,
            &mut self.hover,
            9005,
        );
        if let Some(s) = sfx {
            audio.play_ui_sfx(s, now);
        }
        if hit_create && can_create {
            self.editing = TextField::None;
            let nick = sanitize_nickname(&self.nickname_text);
            let skin = skin_to_u8(self.selected_skin);
            self.room_config.seed = (now * 100_000.0) as u64 ^ 0x51A7_9921;
            let cfg = self.room_config;
            if let Some(c) = self.client.as_mut() {
                c.create_room(nick, skin, cfg);
            }
        }

        let list_box=room_page::LIST;
        let ref_r=room_page::REFRESH;
        let (hit_ref, _) = rpg_button(ref_r, lang.text("Refresh","刷新"), ButtonStyle::Primary, false, pointer, click, &mut self.hover, 9007);
        if self.client.is_none(){
            label(lang.text("Connect to browse rooms","连接服务器后查看房间"),30.,120.,0.8,MUTED);
            if hit_ref{self.reconnect();}
        }
        if let Some(c) = self.client.as_mut() {
            if hit_ref {
                c.request_room_list();
                audio.play_ui_sfx(UiSfx::Click, now);
            }
            let target = self.browser_page.draw(c, list_box, pointer, click, &mut self.hover,lang);
            if let Some(code) = target && c.join_listed(&code, sanitize_nickname(&self.nickname_text),
                skin_to_u8(self.selected_skin)) {
                audio.play_ui_sfx(UiSfx::Click, now);
            }
        }

        OnlineOutcome::Stay
    }

    fn draw_room_lobby(
        &mut self,
        pointer: Vec2,
        now: f32,
        lang: Language,
        hero: &HeroArt,
        audio: &mut GameAudio,
    ) -> OnlineOutcome {
        let click = is_mouse_button_pressed(MouseButton::Left);
        let Some(lobby) = self.client.as_ref().and_then(|c| c.lobby.clone()) else {
            return OnlineOutcome::Stay;
        };
        let ping_ms = self.client.as_ref().map_or(0, |c| c.ping_ms);

        if !self.drawer{
            let me=lobby.slots.iter().find(|s|s.slot==lobby.your_slot);
            let ready=me.is_some_and(|s|s.ready);
            let my_team=me.map_or(0,|s|s.team);
            let remote_profile = self.client.as_ref().and_then(|c| c.download.profile.as_deref());
            let count=if lobby.config.is_survival() && lobby.custom_map.as_ref().is_some_and(|m|m.is_archipelago()||m.is_frost()) {crate::editor::delta::Survey::Archipelago.towns().len()}else{remote_profile.map_or_else(||crate::editor::combat::guards::total(&crate::profile::local()),|p|crate::editor::combat::guards::total(&p.guards))};
            let unready_flash = now < self.unready_flash_until;
            room_stage(&lobby,hero,&self.preview_anim,now,ping_ms as u32,count,self.seats_open,unready_flash,lang);
            let diff_card = Rect::new(306., 34., 168., 92.);
            let badge_rect = Rect::new(336., 5., 134., 22.);
            let overlay_blocks_click = self.profile_diff_open && diff_card.contains(pointer);
            if click && self.profile_diff_open && !diff_card.contains(pointer) && !badge_rect.contains(pointer) {
                self.profile_diff_open = false;
            }
            let allow_under = !overlay_blocks_click;
            let mut hit_opt=|r,text:&str,id,style,sel,allow_click|rpg_button(r,text,style,sel,pointer,click && allow_click,&mut self.hover,id).0;
            // Online / LAN flat pill centered vertically in top bar (y=7, h=18)
            let net_pill = Rect::new(90., 7., 54., 18.);
            draw_flat_panel(net_pill, SURFACE_0, BORDER_SUBTLE);
            draw_rectangle(net_pill.x + 5., net_pill.y + 7., 4., 4., SEMANTIC_OK);
            let net_lbl = if self.lan.is_some(){lang.text("LAN","局域网")}else{lang.text("Online","公网联机")};
            let nsc = (38. / width(net_lbl, 1.).max(1.)).min(0.56);
            label_shadow(
                net_lbl,
                net_pill.x + 12. + ((net_pill.w - 15. - width(net_lbl, nsc)) * 0.5).max(0.),
                net_pill.center().y - height(net_lbl, nsc) * 0.5,
                nsc,
                TEXT_PRIMARY,
            );
            if self.room_toast.as_ref().is_some_and(|(_, until, _)| now >= *until) {
                self.room_toast = None;
            }
            if now<self.copied_until{
                let a = ((self.copied_until - now) / 0.35).clamp(0.0, 1.0);
                draw_flat_toast(lang.text("Code copied","已复制房间号"), ToastTone::Success, a);
            } else if let Some((msg, until, tone)) = self.room_toast.as_ref() {
                let a = ((*until - now) / 0.35).clamp(0.0, 1.0);
                draw_flat_toast(msg, *tone, a);
            }
            if click && badge_rect.contains(pointer) {
                self.profile_diff_open = !self.profile_diff_open;
                audio.play_ui_sfx(UiSfx::Click, now);
            }
            let seats_r = Rect::new(365., 36., 105., 20.);
            let seats = format!(
                "{}  {}/{}   ",
                lang.text("Seats", "席位"),
                lobby.slots.len(),
                crate::net::protocol::MAX_HUMAN_PLAYERS_PER_ROOM
            );
            if hit_opt(seats_r,&seats,9121,ButtonStyle::Primary,false,allow_under){self.seats_open=!self.seats_open;}
            draw_micro_icon(
                if self.seats_open { MicroIcon::ChevronRight } else { MicroIcon::ChevronLeft },
                vec2(seats_r.right() - 10., seats_r.center().y),
                if seats_r.contains(pointer) && allow_under { ACCENT_GOLD } else { TEXT_PRIMARY },
            );
            if self.seats_open{
                let max_scroll = crate::net::protocol::MAX_HUMAN_PLAYERS_PER_ROOM.saturating_sub(10);
                let drawer_r = Rect::new(315., 59., 155., 205.);
                draw_flat_panel(drawer_r, SURFACE_1, BORDER_SUBTLE);
                if allow_under && drawer_r.contains(pointer) && mouse_wheel().1 != 0. {
                    self.seat_scroll = (self.seat_scroll as i32 - mouse_wheel().1.signum() as i32)
                        .clamp(0, max_scroll as i32) as usize;
                }
                rpg_scrollbar(
                    Rect::new(464., 62., 4., 178.),
                    self.seat_scroll,
                    10,
                    crate::net::protocol::MAX_HUMAN_PLAYERS_PER_ROOM,
                );
                let seat_click = click && allow_under;
                for row in 0..10 {
                    let slot = (self.seat_scroll + row) as u8;
                    let y = 61. + row as f32 * 18.;
                    let s = lobby.slots.iter().find(|s| s.slot == slot);
                    let row_r = Rect::new(318., y, 144., 16.);
                    draw_flat_panel(
                        row_r,
                        if slot == lobby.your_slot { SURFACE_HOVER } else { SURFACE_2 },
                        if slot == lobby.your_slot { ACCENT_GOLD } else { BORDER_SUBTLE },
                    );
                    label(&format!("{:02}", slot + 1), 321., y + 4.0, 0.54, ACCENT_GOLD);
                    if let Some(s) = s {
                        draw_rectangle(318., y + 1., 2., 14., team_color(s.team));
                        hero.stage(skin_from_u8(s.skin), &self.preview_anim, vec2(340., y + 15.), 0.45);
                        let name = s.name.chars().take(8).collect::<String>();
                        label(&name, 349., y + 4.0, (41. / width(&name, 1.)).min(0.56), TEXT_PRIMARY);
                        if !lobby.config.is_training() {
                            let team = Rect::new(392., y + 2., 19., 12.);
                            let can_cycle_team = lobby.is_host || slot == lobby.your_slot;
                            label(&format!("T{}", s.team + 1), team.x, y + 4.0, 0.5, team_color(s.team));
                            if seat_click && can_cycle_team && team.contains(pointer) && let Some(c) = &self.client {
                                let next_t = (s.team + 1) % 4;
                                if lobby.is_host {
                                    c.send(&crate::net::protocol::ClientPacket::HostTeam { slot, team: next_t });
                                } else {
                                    c.update_player(skin_to_u8(self.selected_skin), Some(next_t), ready);
                                }
                            }
                        }
                        label(
                            if s.is_host { lang.text("Host", "房主") } else if s.spectator { lang.text("Watch", "观战") } else if s.ready { lang.text("Ready", "已准备") } else { lang.text("Wait", "等待") },
                            412.,
                            y + 4.0,
                            0.54,
                            if s.is_host {
                                ACCENT_GOLD
                            } else if s.ready {
                                SEMANTIC_OK
                            } else if unready_flash && !s.spectator {
                                SEMANTIC_DANGER
                            } else {
                                TEXT_MUTED
                            },
                        );
                        if lobby.is_host && !s.is_host {
                            let armed = self.kick_confirm.is_some_and(|(k, until)| k == slot && now < until);
                            let kick_r = if armed { Rect::new(432., y + 1., 26., 14.) } else { Rect::new(444., y + 1., 14., 14.) };
                            if armed {
                                draw_flat_panel(kick_r, color_u8!(88, 34, 40, 250), SEMANTIC_DANGER);
                                label(lang.text("OK?", "确认"), kick_r.x + 2., y + 4.0, 0.52, TEXT_PRIMARY);
                            } else {
                                draw_micro_icon(
                                    MicroIcon::Close,
                                    kick_r.center(),
                                    if kick_r.contains(pointer) && allow_under { SEMANTIC_DANGER } else { TEXT_MUTED },
                                );
                            }
                            if seat_click && kick_r.contains(pointer) {
                                if armed {
                                    if let Some(c) = &self.client { c.host_remove_slot(slot); }
                                    self.kick_confirm = None;
                                } else {
                                    self.kick_confirm = Some((slot, now + 2.5));
                                }
                            }
                        }
                    } else if lobby.is_host && !lobby.config.survival {
                        label("+ AI", 336., y + 4.0, 0.54, TEXT_SECONDARY);
                        if seat_click && Rect::new(332., y, 60., 15.).contains(pointer) && let Some(c) = &self.client {
                            c.host_add_bot(self.selected_bot_preset, slot % 4);
                        }
                    } else if lobby.config.is_survival() {
                        label(
                            lang.text("Auto AI (Hard)", "开局补困难AI"),
                            336.,
                            y + 4.0,
                            0.50,
                            TEXT_MUTED,
                        );
                    } else {
                        label("-", 336., y + 4.0, 0.54, TEXT_MUTED);
                    }
                }
                let hint_str;
                let hint = if self.seat_scroll < max_scroll {
                    lang.text("Scroll more", "滚轮更多")
                } else {
                    hint_str = format!(
                        "{:02}-{:02}{}",
                        self.seat_scroll + 1,
                        self.seat_scroll + 10,
                        lang.text("", " 号")
                    );
                    &hint_str
                };
                label(hint, 320., 249., 0.50, TEXT_MUTED);
                draw_micro_icon(
                    if self.seat_scroll < max_scroll { MicroIcon::ChevronDown } else { MicroIcon::ChevronUp },
                    vec2(320. + width(hint, 0.50) + 6., 252.),
                    TEXT_MUTED,
                );
                let watching = me.is_some_and(|s| s.spectator);
                let watch_r = Rect::new(392., 244., 72., 16.);
                let watch_lbl = if watching {
                    lang.text("Play", "返回参战")
                } else {
                    lang.text("Spectate", "观战席")
                };
                if hit_opt(watch_r, watch_lbl, 9138, ButtonStyle::Ghost, watching, allow_under)
                    && let Some(c) = &self.client
                {
                    c.send(&crate::net::protocol::ClientPacket::Spectate(!watching));
                    audio.play_ui_sfx(UiSfx::Click, now);
                }
            }
            let leave_armed = now < self.leave_confirm_until;
            let leave_lbl = if leave_armed {
                lang.text("Confirm?", "确认离开?")
            } else {
                lang.text("Leave", "离开房间")
            };
            let leave_btn_hit = hit_opt(
                Rect::new(10., 5., 76., 22.),
                leave_lbl,
                9122,
                ButtonStyle::Danger,
                leave_armed,
                true,
            );
            let esc_pressed = is_key_pressed(KeyCode::Escape);
            if leave_btn_hit {
                if leave_armed {
                    self.leave_confirm_until = 0.0;
                    if let Some(lan) = &mut self.lan {
                        lan.cancel(&mut self.client, "");
                    } else if let Some(c) = &mut self.client {
                        c.leave_room();
                        c.request_room_list();
                    }
                    return OnlineOutcome::Stay;
                }
                self.leave_confirm_until = now + 3.0;
                self.room_toast = Some((
                    lang.text("Press again to leave room", "再次点击或按 Esc 确认离开房间").to_owned(),
                    now + 3.0,
                    ToastTone::Warn,
                ));
                audio.play_ui_sfx(UiSfx::Click, now);
            } else if esc_pressed {
                if self.profile_diff_open {
                    self.profile_diff_open = false;
                } else if self.map_picker_open {
                    self.map_picker_open = false;
                } else if self.mode_picker_open {
                    self.mode_picker_open = false;
                } else if self.seats_open {
                    self.seats_open = false;
                } else if leave_armed {
                    self.leave_confirm_until = 0.0;
                    if let Some(lan) = &mut self.lan {
                        lan.cancel(&mut self.client, "");
                    } else if let Some(c) = &mut self.client {
                        c.leave_room();
                        c.request_room_list();
                    }
                    return OnlineOutcome::Stay;
                } else {
                    self.leave_confirm_until = now + 3.0;
                    self.room_toast = Some((
                        lang.text("Press again to leave room", "再次点击或按 Esc 确认离开房间").to_owned(),
                        now + 3.0,
                        ToastTone::Warn,
                    ));
                    audio.play_ui_sfx(UiSfx::Click, now);
                }
            }
            if hit_opt(Rect::new(238.,7.,44.,18.),lang.text("Copy","复制"),9123,ButtonStyle::Normal,false,true){macroquad::miniquad::window::clipboard_set(&lobby.code);self.copied_until=now+1.6;}

            if lobby.is_host
                && lobby.config.is_survival()
                && let Some(ruin) = self.pending_survival_map.take()
                && let Some(c) = &self.client
            {
                c.send(&crate::net::protocol::ClientPacket::HostSetCustomMap(
                    ruin.packet(),
                ));
            }
            // Bottom-left Room Mode Control Module — 100% visually & structurally aligned with Singleplayer Lobby!
            let stage_mode = if lobby.config.is_training() {
                2usize
            } else if lobby.config.is_survival() {
                0usize
            } else {
                1usize
            };
            if stage_mode != 0 {
                self.map_picker_open = false;
            }
            let islands = lobby.custom_map.as_ref().map_or(0, |m| {
                if m.is_frost() {
                    2
                } else {
                    m.is_archipelago() as usize
                }
            });
            let mode_titles = [
                lang.text("Survival", "生存模式"),
                lang.text("Custom", "自定义对战"),
                lang.text("Training", "综合训练基地"),
            ];
            let mode_subs = [
                lang.text("24P · Hard AI Fill", "24人满编 · 空位补困难AI"),
                lang.text("TDM / Control", "团竞 · 占点 · 自制图"),
                lang.text("Co-op Range", "五区自由训练"),
            ];
            let picker_open = self.mode_picker_open && lobby.is_host;
            let map_open = !picker_open && self.map_picker_open && lobby.is_host && stage_mode == 0;
            let stage_panel = if picker_open || map_open {
                Rect::new(10., 118., 136., 144.)
            } else if stage_mode == 0 {
                Rect::new(10., 120., 136., 142.)
            } else {
                Rect::new(10., 144., 136., 118.)
            };
            draw_flat_panel(stage_panel, with_alpha(SURFACE_1, 0.94), BORDER_SUBTLE);

            let draw_mode_card = |r: Rect, idx: usize, is_active: bool, show_switch: bool| -> bool {
                let over = lobby.is_host && r.contains(pointer);
                let fill = if over { SURFACE_HOVER } else { SURFACE_2 };
                let border = if is_active {
                    ACCENT_GOLD
                } else if over {
                    BORDER_ACTIVE
                } else {
                    BORDER_SUBTLE
                };
                draw_flat_panel(r, fill, border);
                if is_active {
                    draw_rectangle(r.x + 1., r.y + 3., 2., r.h - 6., ACCENT_GOLD);
                }
                let img_h = (r.h - 5.).clamp(16., 22.);
                let img_w = (img_h * 39. / 22.).round();
                if idx == 0 {
                    crate::menu::tactical_thumbnail(r, islands);
                } else {
                    crate::menu::backdrop::picture(
                        idx,
                        Rect::new(r.x + 4., (r.center().y - img_h * 0.5).round(), img_w, img_h),
                        1.,
                    );
                }
                let tx = r.x + img_w + 8.;
                let tw = r.w - img_w - 11.;
                let t_str = mode_titles[idx];
                let ts = ((tw - 2.) / width(t_str, 1.).max(1.)).min(0.66);
                label_shadow(
                    t_str,
                    (tx + (tw - width(t_str, ts)) * 0.5).round(),
                    (r.y + 2. + (r.h * 0.52 - height(t_str, ts)) * 0.5).round(),
                    ts,
                    if is_active { ACCENT_GOLD } else { TEXT_PRIMARY },
                );
                if show_switch && lobby.is_host {
                    let sw_lbl = lang.text("Switch Mode", "切换模式");
                    let sc = 0.50f32.min((tw - 10.) / width(sw_lbl, 1.).max(1.));
                    let sw = width(sw_lbl, sc);
                    let total_w = sw + 8.;
                    let sx = (tx + (tw - total_w) * 0.5).round();
                    let sy = (r.bottom() - 12. + (10. - height(sw_lbl, sc)) * 0.5).round();
                    label_shadow(sw_lbl, sx, sy, sc, TEXT_SECONDARY);
                    draw_micro_icon(
                        MicroIcon::ChevronDown,
                        vec2(sx + sw + 5., r.bottom() - 7.),
                        if over { ACCENT_GOLD } else { TEXT_SECONDARY },
                    );
                } else {
                    let s_str = mode_subs[idx];
                    let ss = ((tw - 2.) / width(s_str, 1.).max(1.)).min(0.48);
                    label_shadow(
                        s_str,
                        (tx + (tw - width(s_str, ss)) * 0.5).round(),
                        (r.bottom() - 11. + (9. - height(s_str, ss)) * 0.5).round(),
                        ss,
                        TEXT_SECONDARY,
                    );
                }
                over && click
            };

            if picker_open {
                let hdr_r = Rect::new(14., 121., 128., 14.);
                label_shadow(lang.text("SELECT MODE", "选择游戏模式"), hdr_r.x + 2., hdr_r.y + 2., 0.54, TEXT_SECONDARY);
                let close_r = Rect::new(hdr_r.right() - 32., hdr_r.y, 32., 14.);
                let close_hot = close_r.contains(pointer);
                label_shadow(lang.text("Hide", "收起"), close_r.x + 2., close_r.y + 2., 0.50, if close_hot { ACCENT_GOLD } else { TEXT_MUTED });
                draw_micro_icon(MicroIcon::ChevronUp, vec2(close_r.right() - 5., close_r.center().y), if close_hot { ACCENT_GOLD } else { TEXT_MUTED });
                if close_hot && click {
                    self.mode_picker_open = false;
                }
                for idx in 0..3 {
                    let r = Rect::new(14., 138. + idx as f32 * 27., 128., 25.);
                    if draw_mode_card(r, idx, stage_mode == idx, false) {
                        let mut next_cfg = lobby.config;
                        match idx {
                            0 => {
                                next_cfg.survival = true;
                                next_cfg.control_point = false;
                                next_cfg.fog_of_war = true;
                            }
                            2 => {
                                next_cfg = RoomConfig::training();
                            }
                            _ => {
                                next_cfg.survival = false;
                                next_cfg.control_point = false;
                                next_cfg.fog_of_war = true;
                            }
                        }
                        if let Some(c) = &self.client {
                            c.host_set_config(next_cfg);
                        }
                        self.mode_picker_open = false;
                        self.map_picker_open = false;
                        audio.play_ui_sfx(UiSfx::Click, now);
                    }
                }
            } else if map_open {
                let hdr_r = Rect::new(14., 121., 128., 14.);
                label_shadow(lang.text("SELECT MAP", "选择生存地图"), hdr_r.x + 2., hdr_r.y + 2., 0.54, TEXT_SECONDARY);
                let close_r = Rect::new(hdr_r.right() - 32., hdr_r.y, 32., 14.);
                let close_hot = close_r.contains(pointer);
                label_shadow(lang.text("Hide", "收起"), close_r.x + 2., close_r.y + 2., 0.50, if close_hot { ACCENT_GOLD } else { TEXT_MUTED });
                draw_micro_icon(MicroIcon::ChevronUp, vec2(close_r.right() - 5., close_r.center().y), if close_hot { ACCENT_GOLD } else { TEXT_MUTED });
                if close_hot && click {
                    self.map_picker_open = false;
                }
                let ruins = [
                    crate::editor::ruins::Ruin::Delta,
                    crate::editor::ruins::Ruin::Archipelago,
                    crate::editor::ruins::Ruin::Frost,
                ];
                for (m, ruin) in ruins.into_iter().enumerate() {
                    let r = Rect::new(14., 138. + m as f32 * 27., 128., 25.);
                    if crate::menu::draw_survival_map_card(r, m, islands == m, lang, pointer) && click {
                        if let Some(c) = &self.client {
                            c.send(&crate::net::protocol::ClientPacket::HostSetCustomMap(
                                ruin.packet(),
                            ));
                        }
                        self.map_picker_open = false;
                        audio.play_ui_sfx(UiSfx::Click, now);
                    }
                }
            } else {
                // Collapsed Visual Mode Thumbnail Card (identical to Singleplayer!)
                let mode_r = if stage_mode == 0 {
                    Rect::new(14., 124., 128., 34.)
                } else {
                    Rect::new(14., 148., 128., 36.)
                };
                if draw_mode_card(mode_r, stage_mode, false, true) {
                    self.map_picker_open = false;
                    self.mode_picker_open = true;
                    audio.play_ui_sfx(UiSfx::Click, now);
                }
                if stage_mode == 0
                    && crate::menu::draw_survival_map_button(
                        Rect::new(14., 162., 128., 22.),
                        islands,
                        lang,
                        pointer,
                        lobby.is_host,
                    )
                    && click
                {
                    self.map_picker_open = true;
                    audio.play_ui_sfx(UiSfx::Click, now);
                }

                // Context-sensitive 1-click sub-rule strip right beneath the thumbnail card
                let sub_y = 188.;
                if stage_mode == 0 {
                    // Mist Valley Survival: 1-click Solo / Duo / Squad pills
                    let presets = [
                        (0u8, lang.text("Solo", "单排")),
                        (1u8, lang.text("Duo", "双排")),
                        (2u8, lang.text("Squad", "四排")),
                    ];
                    for (k, (p_id, p_lbl)) in presets.into_iter().enumerate() {
                        let r = Rect::new(14. + k as f32 * 43.5, sub_y, 41., 16.);
                        let active = lobby.config.team_preset == p_id;
                        let st = if active {
                            ButtonStyle::Primary
                        } else if lobby.is_host {
                            ButtonStyle::Normal
                        } else {
                            ButtonStyle::Disabled
                        };
                        if hit_opt(r, p_lbl, 9130 + k as u64, st, active, lobby.is_host)
                            && let Some(c) = &self.client
                        {
                            let mut next_cfg = lobby.config;
                            next_cfg.team_preset = p_id;
                            c.host_set_config(next_cfg);
                            audio.play_ui_sfx(UiSfx::Click, now);
                        }
                    }
                } else if stage_mode == 1 {
                    // Custom Match: 1-click TDM | Control + Map/Rules shortcut
                    let is_cp = lobby.config.is_control_point();
                    let tdm_r = Rect::new(14., sub_y, 42., 16.);
                    let cp_r = Rect::new(58., sub_y, 42., 16.);
                    let map_r = Rect::new(102., sub_y, 40., 16.);
                    if hit_opt(
                        tdm_r,
                        lang.text("TDM", "团竞"),
                        9135,
                        if !is_cp { ButtonStyle::Primary } else if lobby.is_host { ButtonStyle::Normal } else { ButtonStyle::Disabled },
                        !is_cp,
                        lobby.is_host,
                    ) && let Some(c) = &self.client
                    {
                        let mut next_cfg = lobby.config;
                        next_cfg.survival = false;
                        next_cfg.control_point = false;
                        c.host_set_config(next_cfg);
                        audio.play_ui_sfx(UiSfx::Click, now);
                    }
                    if hit_opt(
                        cp_r,
                        lang.text("Control", "占点"),
                        9136,
                        if is_cp { ButtonStyle::Primary } else if lobby.is_host { ButtonStyle::Normal } else { ButtonStyle::Disabled },
                        is_cp,
                        lobby.is_host,
                    ) && let Some(c) = &self.client
                    {
                        let mut next_cfg = lobby.config;
                        next_cfg.survival = false;
                        next_cfg.control_point = true;
                        c.host_set_config(next_cfg);
                        audio.play_ui_sfx(UiSfx::Click, now);
                    }
                    if hit_opt(map_r, lang.text("Maps", "选图"), 9137, ButtonStyle::Normal, false, true) {
                        self.drawer = true;
                    }
                } else {
                    // Training Camp: clean flat status tag
                    let info_r = Rect::new(14., sub_y, 128., 16.);
                    draw_flat_panel(info_r, SURFACE_0, BORDER_SUBTLE);
                    let info_txt = lang.text("5 Zones · Free Supply", "五区自由训练 · 无限补给");
                    let isc = ((info_r.w - 8.) / width(info_txt, 1.).max(1.)).min(0.50);
                    label(
                        info_txt,
                        (info_r.center().x - width(info_txt, isc) * 0.5).round(),
                        (info_r.center().y - height(info_txt, isc) * 0.5).round(),
                        isc,
                        TEXT_SECONDARY,
                    );
                }

                // Compact secondary Rules / Map Preview button
                let rules_lbl = if lobby.is_host {
                    lang.text("Map & Rules", "地图与高级规则")
                } else {
                    lang.text("View Map & Rules", "查看地图与规则")
                };
                if hit_opt(Rect::new(14., 208., 128., 16.), rules_lbl, 9124, ButtonStyle::Normal, false, true) {
                    self.drawer = true;
                }
            }

            // Compact flat quick-skin switcher right on the room stage bottom-center
            let skin_bar = Rect::new(152., 234., 118., 22.);
            draw_flat_panel(skin_bar, with_alpha(SURFACE_1, 0.92), BORDER_SUBTLE);
            let sp_r = Rect::new(skin_bar.x + 2., skin_bar.y + 2., 18., 18.);
            let sn_r = Rect::new(skin_bar.right() - 20., skin_bar.y + 2., 18., 18.);
            let hsp = hit_opt(sp_r, "", 9126, ButtonStyle::Ghost, false, true);
            let hsn = hit_opt(sn_r, "", 9127, ButtonStyle::Ghost, false, true);
            draw_micro_icon(MicroIcon::ChevronLeft, sp_r.center(), if sp_r.contains(pointer) { ACCENT_GOLD } else { TEXT_PRIMARY });
            draw_micro_icon(MicroIcon::ChevronRight, sn_r.center(), if sn_r.contains(pointer) { ACCENT_GOLD } else { TEXT_PRIMARY });
            let sname = self.selected_skin.label(lang);
            let ssc = (72. / width(sname, 1.).max(1.)).min(0.56);
            label_shadow(
                sname,
                (skin_bar.center().x - width(sname, ssc) * 0.5).round(),
                (skin_bar.center().y - height(sname, ssc) * 0.5).round(),
                ssc,
                TEXT_PRIMARY,
            );
            if (hsp || hsn) && let Some(c) = &self.client {
                self.selected_skin = if hsp { self.selected_skin.prev() } else { self.selected_skin.next() };
                c.update_player(skin_to_u8(self.selected_skin), Some(my_team), ready);
                audio.play_ui_sfx(UiSfx::Click, now);
            }
            // Start / Ready button anchored identically to Singleplayer PLAY (`14, 228, 128, 30`)
            let active_humans: Vec<_> = lobby.slots.iter().filter(|s| s.is_human && !s.spectator).collect();
            let ready_count = active_humans.iter().filter(|s| s.ready).count();
            let total_humans = active_humans.len();
            let all_ready = ready_count == total_humans;
            let start_lbl = if lobby.is_host {
                if !all_ready {
                    format!(
                        "{} ({ready_count}/{total_humans} {})",
                        lang.text("Start", "开始游戏"),
                        lang.text("Ready", "就绪")
                    )
                } else if lobby.config.is_training() {
                    lang.text("Start Training", "开始训练").to_owned()
                } else {
                    lang.text("Start", "开始游戏").to_owned()
                }
            } else if ready {
                lang.text("Unready", "取消准备").to_owned()
            } else {
                lang.text("Ready", "准备").to_owned()
            };
            if hit_opt(Rect::new(14.,228.,128.,30.),&start_lbl,9125,ButtonStyle::Hero,false,true)&& let Some(c)=&self.client{
                if lobby.is_host {
                    if !all_ready {
                        self.unready_flash_until = now + 2.2;
                        self.seats_open = true;
                        let unready_n = total_humans.saturating_sub(ready_count);
                        self.room_toast = Some((
                            match lang {
                                Language::English => format!("{unready_n} player(s) not ready"),
                                Language::SimplifiedChinese => format!("还有 {unready_n} 名玩家未准备"),
                            },
                            now + 2.5,
                            ToastTone::Danger,
                        ));
                        audio.play_ui_sfx(UiSfx::Cancel, now);
                    } else {
                        c.host_start_match();
                    }
                } else {
                    c.update_player(skin_to_u8(self.selected_skin),None,!ready);
                }
            }
            // Host Config Diff Card (hover or click top-right badge)
            if self.profile_diff_open || badge_rect.contains(pointer) {
                draw_profile_diff_card(remote_profile, count, lang);
            }
            if let Some(e)=self.client.as_ref().and_then(|c|c.last_error.as_ref()){label_shadow(e,150.,254.,0.56,SEMANTIC_DANGER);}
            return OnlineOutcome::Stay
        }
        let drawer_bg = if lobby.config.is_training() {
            2
        } else if lobby.config.is_survival() {
            0
        } else {
            1
        };
        crate::menu::backdrop::landscape(drawer_bg, now);
        draw_rectangle(0.,0.,480.,270.,with_alpha(SURFACE_0, 0.85));
        let panel = Rect::new(14.0, 12.0, WIDTH - 28.0, HEIGHT - 24.0);
        draw_flat_panel(panel, SURFACE_1, BORDER_SUBTLE);
        // Room header
        if let Some(lan) = &mut self.lan {
            let addr = if lobby.is_host { lan.address() } else { self.client.as_ref().unwrap().server_label.clone() };
            label_shadow(&format!("{} {}   {addr}", lang.text("Room","灯下"), lobby.code), 23., 22., 0.55, GOLD);
            if lobby.is_host && rpg_button(Rect::new(267., 19., 62., 16.), lang.text("Switch","切换显示"), ButtonStyle::Ghost, false, pointer, click, &mut self.hover, 9199).0 {
                lan.card += 1;
            }
        } else {
            let title = format!("{}   {}",lobby.code,lang.text("Share this room code","发给好友输入即可加入"));
            label_shadow(&title, panel.x + 12.0, panel.y + 8.0, 0.86, GOLD);
        }
        let ptxt = if ping_ms == 0 { lang.text("RTT --", "延迟 --").to_owned() } else { format!("{} {ping_ms} ms", lang.text("RTT","延迟")) };
        label(&ptxt, panel.right() - 122.0, panel.y + 11.0, 0.58, if ping_ms == 0 { TEXT_SECONDARY } else { SEMANTIC_OK });

        let leave_r = Rect::new(panel.right() - 62.0, panel.y + 7.0, 52.0, 16.0);
        if rpg_button(leave_r,lang.text("Back","收起"),ButtonStyle::Primary,false,pointer,click,&mut self.hover,9101).0||is_key_pressed(KeyCode::Escape){self.drawer=false;return OnlineOutcome::Stay;}
        draw_accent_divider(panel.x + 10.0, panel.y + 27.0, panel.w - 20.0, BORDER_SUBTLE);

        // Left: Live generated map preview (exact single-player Editor style with spawn points!)
        let active = lobby.slots.iter().filter(|s| !s.spectator).count().max(2);
        let desired_players = usize::from(lobby.config.map_players)
            .max(active)
            .clamp(4, MAX_SLOTS);
        let need_regen = self
            .preview_board
            .as_ref()
            .is_none_or(|(s, n, _, _)| *s != lobby.config.seed || *n != desired_players);
        if lobby.config.is_training() {
            if self.preview_board.as_ref().is_none_or(|(s, n, _, _)| *s != u64::MAX || *n != 44) {
                let tb = training_template_board().clone();
                self.preview_board = Some((u64::MAX, 44, tb, vec![ivec2(10, 6)]));
            }
        } else if let Some((board, spawns)) = lobby
            .custom_map
            .as_ref()
            .and_then(crate::net::protocol::CustomMap::decode)
        {
            let spawns = crate::editor::ruins::Ruin::identify(&board).map_or(spawns, |r|
                r.points(active));
            self.preview_board = Some((lobby.config.seed, 0, board, spawns));
        } else if need_regen {
            let (b, sp) = Board::generate_level(lobby.config.seed, desired_players);
            self.preview_board = Some((lobby.config.seed, desired_players, b, sp));
        }

        let map_col_w = 116.0;
        let map_box = Rect::new(panel.x + 10.0, panel.y + 34.0, map_col_w, 128.0);
        let map_view = Rect::new(map_box.x, map_box.y, 116.0, 116.0);
        draw_rectangle(map_box.x, map_box.y, map_box.w, map_box.h, color_u8!(8, 12, 18, 255));
        draw_hairline_rect(map_box, with_alpha(BORDER_SUBTLE, 0.9));
        if let Some((_, _, ref pb, ref spawns)) = self.preview_board {
            // Retain the generator's original slot list for editing. Match deployment
            // uses tactical points derived from the actual non-spectator population.
            let spawns = if lobby.custom_map.is_none() {
                if need_regen || self.preview_random_points.len() != active {
                    self.preview_random_points = crate::editor::combat::preview_random_spawn_points(
                        pb, active, lobby.config.seed,
                    );
                }
                &self.preview_random_points
            } else {
                spawns
            };
            let side = pb.side().max(1) as f32;
            let cpx = map_view.w / side;
            for ty in 0..pb.side() as i32 {
                for tx in 0..pb.side() as i32 {
                    let kind = pb.cell_kind(ivec2(tx, ty));
                    let col = if matches!(pb.side(),193|255|384) {crate::view::valley::swatch(pb,tx,ty)}else{match kind {
                        CellKind::Void => color_u8!(7, 10, 16, 255),
                        CellKind::Floor => {
                            if (tx + ty) % 2 == 0 {
                                color_u8!(22, 34, 42, 255)
                            } else {
                                color_u8!(19, 30, 38, 255)
                            }
                        }
                        CellKind::WoodLow => color_u8!(145, 96, 52, 255),
                        CellKind::WoodHigh => color_u8!(110, 70, 38, 255),
                        CellKind::StoneLow => color_u8!(96, 110, 118, 255),
                        CellKind::StoneHigh | CellKind::Boundary => color_u8!(66, 78, 86, 255),
                    }};
                    draw_rectangle(
                        map_view.x + tx as f32 * cpx,
                        map_view.y + ty as f32 * cpx,
                        cpx.ceil(),
                        cpx.ceil(),
                        col,
                    );
                }
            }
            for (idx, sp) in spawns.iter().enumerate().filter(|_| !lobby.config.survival) {
                let cx = map_view.x + (sp.x as f32 + 0.5) * cpx;
                let cy = map_view.y + (sp.y as f32 + 0.5) * cpx;
                draw_circle(cx, cy, 4.2, color_u8!(12, 26, 36, 220));
                draw_circle_lines(cx, cy, 4.2, 0.9, AQUA);
                let num = format!("{}", idx + 1);
                let nw = width(&num, 0.40);
                label(&num, cx - nw * 0.5, cy - 2.6, 0.40, IVORY);
            }
            let meta = if lobby.config.is_training() {
                lang.text("5 zones · All gear · Targets", "五大分区 · 全武器靶场 · 免费练枪").to_owned()
            } else if lobby.config.is_survival() {
                lang.text("Choose when to jump","同机飞越 · 自选离机时机").to_owned()
            } else {
                crate::editor::ruins::Ruin::identify(pb).map_or_else(
                    || format!("{}x{} · {} {}", pb.side(), pb.side(), spawns.len(),lang.text("spawns","出生点")),
                    |r| {
                        use crate::editor::ruins::Ruin::*;
                        lang.text(match r {
                            Kiln => "2-6 · Close combat",
                            Court => "4-12 · Three lanes",
                            Bridge => "6-16 · Mixed ranges",
                            Moon => "4v4 · Two zones",
                            Archipelago => "8-32 · Island combat",
                            Frost=>"8-32 · Frozen crossing",Delta => "8-32 · Valley trek",
                        },r.hint()).to_owned()
                    },
                )
            };
            let cap_r = Rect::new(map_box.x, map_view.bottom(), map_box.w, 12.0);
            draw_rectangle(cap_r.x, cap_r.y, cap_r.w, cap_r.h, SURFACE_0);
            draw_rectangle(cap_r.x, cap_r.y, cap_r.w, 1.0, BORDER_SUBTLE);
            let msc = ((cap_r.w - 6.0) / width(&meta, 1.0).max(1.0)).min(0.46);
            label(&meta, cap_r.x + 3.0, cap_r.center().y - height(&meta, msc) * 0.5, msc, TEXT_SECONDARY);
        }

        // Bottom-left: My skin & team
        let me_box = Rect::new(panel.x + 10.0, map_box.bottom() + 6.0, map_col_w, panel.bottom() - map_box.bottom() - 16.0);
        draw_flat_panel(me_box, SURFACE_2, BORDER_SUBTLE);
        let my_slot_info = lobby.slots.iter().find(|s| s.slot == lobby.your_slot);
        let my_team = my_slot_info.map_or(0, |s| s.team);
        let ready = my_slot_info.is_some_and(|s| s.ready);
        hero.draw_skin(
            self.selected_skin,
            &self.preview_anim,
            vec2(me_box.x + 22.0, me_box.bottom() - 8.0),
            false,
            WHITE,
        );
        label_shadow(self.selected_skin.label(lang), me_box.x + 44.0, me_box.y + 6.0, 0.48, IVORY);
        let ps = Rect::new(me_box.x + 44.0, me_box.y + 20.0, 22.0, 14.0);
        let ns = Rect::new(me_box.x + 70.0, me_box.y + 20.0, 22.0, 14.0);
        let (hp, _) = rpg_button(ps, "", ButtonStyle::Ghost, false, pointer, click, &mut self.hover, 9102);
        let (hn, _) = rpg_button(ns, "", ButtonStyle::Ghost, false, pointer, click, &mut self.hover, 9103);
        draw_micro_icon(MicroIcon::ChevronLeft, ps.center(), if ps.contains(pointer) { ACCENT_GOLD } else { TEXT_PRIMARY });
        draw_micro_icon(MicroIcon::ChevronRight, ns.center(), if ns.contains(pointer) { ACCENT_GOLD } else { TEXT_PRIMARY });
        if hp || hn {
            self.selected_skin = if hp { self.selected_skin.prev() } else { self.selected_skin.next() };
            if let Some(c) = &self.client {
                c.update_player(skin_to_u8(self.selected_skin), Some(my_team), ready);
            }
            audio.play_ui_sfx(UiSfx::Click, now);
        }
        let team_btn = Rect::new(me_box.x + 44.0, me_box.y + 40.0, me_box.w - 49.0, 15.0);
        let team_lbl = if lobby.config.is_training() {
            lang.text("Free Practice","自由练习").into()
        } else {
            format!("{} {}",lang.text("Team","阵营"), my_team + 1)
        };
        let (ht, _) = rpg_button(
            team_btn,
            &team_lbl,
            ButtonStyle::Ghost,
            false,
            pointer,
            click,
            &mut self.hover,
            9104,
        );
        if ht && !lobby.config.is_training() {
            let next_t = (my_team + 1) % 4;
            if let Some(c) = &self.client {
                c.update_player(skin_to_u8(self.selected_skin), Some(next_t), ready);
            }
            audio.play_ui_sfx(UiSfx::Click, now);
        }

        // Middle: Participant Roster
        let roster = Rect::new(map_box.right() + 8.0, panel.y + 34.0, 154.0, panel.h - 44.0);
        draw_flat_panel(roster, SURFACE_0, BORDER_SUBTLE);
        let hdr = format!(
            "{} ({})",lang.text("Roster","参战列表"),
            lobby.slots.iter().filter(|s| !s.spectator).count()
        );
        label_shadow(&hdr, roster.x + 7.0, roster.y + 5.0, 0.58, TEXT_PRIMARY);

        let mut remove_bot_slot: Option<u8> = None;
        let unready_flash = now < self.unready_flash_until;
        for (idx, s) in lobby.slots.iter().take(16).enumerate() {
            let row = Rect::new(
                roster.x + 5.0,
                roster.y + 17.0 + (idx as f32) * 11.2,
                roster.w - 10.0,
                10.5,
            );
            let is_me = s.slot == lobby.your_slot;
            draw_rectangle(
                row.x,
                row.y,
                row.w,
                row.h,
                if is_me { SURFACE_HOVER } else { SURFACE_2 },
            );
            let tc = if s.spectator { TEXT_MUTED } else { team_color(s.team) };
            draw_rectangle(row.x, row.y, 2.5, row.h, tc);
            label(&format!("{:02}", s.slot + 1), row.x + 4.5, row.y + 3.0, 0.44, TEXT_MUTED);
            let disp_name = if s.is_human {
                s.name.clone()
            } else {
                view::short_bot_label(&s.name)
            };
            let line = if s.spectator || lobby.config.is_training() {
                disp_name
            } else {
                format!("{disp_name}·T{}", s.team + 1)
            };
            let max_name_w = if lobby.is_host && !s.is_host { 64. } else { 88. };
            let name_sc = (max_name_w / width(&line, 1.).max(1.)).min(0.46);
            label(&line, row.x + 15.0, row.y + 3.0, name_sc, if s.is_human { TEXT_PRIMARY } else { TEXT_MUTED });

            // Ready status shifted cleanly LEFT of the frameless close icon (zero overlap!)
            if s.is_human && !s.spectator {
                let (state, color) = if s.is_host {
                    (lang.text("Host","房主"), ACCENT_GOLD)
                } else if s.ready {
                    (lang.text("Ready","已准备"), SEMANTIC_OK)
                } else {
                    (lang.text("Wait","未准备"), if unready_flash { SEMANTIC_DANGER } else { TEXT_MUTED })
                };
                let right_edge = if lobby.is_host && !s.is_host { row.right() - 28. } else { row.right() - 4. };
                let sw = width(state, 0.46);
                label(state, right_edge - sw, row.y + 3.0, 0.46, color);
            } else if s.spectator {
                let state = lang.text("Watch", "观战");
                let right_edge = if lobby.is_host && !s.is_host { row.right() - 28. } else { row.right() - 4. };
                label(state, right_edge - width(state, 0.46), row.y + 3.0, 0.46, TEXT_MUTED);
            }
            if lobby.is_host && !s.is_host {
                let armed = self.kick_confirm.is_some_and(|(k, until)| k == s.slot && now < until);
                let del_r = if armed {
                    Rect::new(row.right() - 25.0, row.y, 24.0, 10.5)
                } else {
                    Rect::new(row.right() - 14.0, row.y, 13.0, 10.5)
                };
                if armed {
                    draw_flat_panel(del_r, color_u8!(88, 34, 40, 250), SEMANTIC_DANGER);
                    label(lang.text("OK?", "确认"), del_r.x + 2.5, row.y + 3.0, 0.45, TEXT_PRIMARY);
                } else {
                    draw_micro_icon(
                        MicroIcon::Close,
                        del_r.center(),
                        if del_r.contains(pointer) { SEMANTIC_DANGER } else { TEXT_MUTED },
                    );
                }
                if click && del_r.contains(pointer) {
                    if armed {
                        remove_bot_slot = Some(s.slot);
                        self.kick_confirm = None;
                    } else {
                        self.kick_confirm = Some((s.slot, now + 2.5));
                    }
                }
            }
        }
        if let Some(slot) = remove_bot_slot {
            if let Some(c) = &self.client {
                c.host_remove_slot(slot);
            }
            audio.play_ui_sfx(UiSfx::Click, now);
        }

        // Right: Host rules + Add Bot + Start button
        let rx = roster.right() + 8.0;
        let rw = panel.right() - rx - 10.0;
        let cfg_box = Rect::new(rx, panel.y + 34.0, rw, 158.0);
        draw_flat_panel(cfg_box, SURFACE_2, BORDER_SUBTLE);
        let mut cfg = lobby.config;
        let mut cfg_changed = false;

        // 3 clear Solo-aligned primary mode tabs right at the top of the rules card:
        // Valley (Survival) | Custom (TDM/Control) | Training (Base)
        let cur_primary = if cfg.is_training() {
            2usize
        } else if cfg.is_survival() {
            0usize
        } else {
            1usize
        };
        let tab_w = ((rw - 12.) / 3.).floor();
        let tab_labels = [
            lang.text("Survival", "生存"),
            lang.text("Custom", "自定义"),
            lang.text("Training", "训练营"),
        ];
        for (idx, lbl) in tab_labels.into_iter().enumerate() {
            let tr = Rect::new(rx + 4. + idx as f32 * (tab_w + 2.), cfg_box.y + 3., tab_w, 15.);
            let active = cur_primary == idx;
            let st = if active {
                ButtonStyle::Primary
            } else if lobby.is_host {
                ButtonStyle::Normal
            } else {
                ButtonStyle::Disabled
            };
            if rpg_button(tr, lbl, st, active, pointer, click && lobby.is_host, &mut self.hover, 9170 + idx as u64).0 {
                match idx {
                    0 => {
                        cfg.survival = true;
                        cfg.control_point = false;
                        cfg.fog_of_war = true;
                    }
                    2 => {
                        cfg = RoomConfig::training();
                    }
                    _ => {
                        cfg.survival = false;
                        cfg.control_point = false;
                        cfg.fog_of_war = true;
                    }
                }
                cfg_changed = true;
            }
        }
        // Sub-mode row (y = +21..35): TDM/Control toggle on Custom, or Squad preset on Valley
        let preset_name = match team_preset_from_u8(cfg.team_preset) {
            TeamPreset::Solo => lang.text("Solo", "1人单排"),
            TeamPreset::Duo => lang.text("Duo", "2人双排"),
            TeamPreset::Squad => lang.text("Squad", "4人四排"),
            TeamPreset::Custom => lang.text("Teams", "自定义阵营"),
        };
        if cur_primary == 1 {
            let is_cp = cfg.is_control_point();
            if rpg_button(
                Rect::new(rx + 4., cfg_box.y + 21., 40., 14.),
                lang.text("TDM", "团竞"),
                if !is_cp { ButtonStyle::Primary } else if lobby.is_host { ButtonStyle::Ghost } else { ButtonStyle::Disabled },
                !is_cp,
                pointer,
                click && lobby.is_host,
                &mut self.hover,
                9174,
            ).0 {
                cfg.control_point = false;
                cfg_changed = true;
            }
            if rpg_button(
                Rect::new(rx + 46., cfg_box.y + 21., 40., 14.),
                lang.text("CP", "占点"),
                if is_cp { ButtonStyle::Primary } else if lobby.is_host { ButtonStyle::Ghost } else { ButtonStyle::Disabled },
                is_cp,
                pointer,
                click && lobby.is_host,
                &mut self.hover,
                9175,
            ).0 {
                cfg.control_point = true;
                cfg_changed = true;
            }
        } else if cur_primary == 0 {
            label(
                &format!("{} · {preset_name}", lang.text("Survival", "生存")),
                cfg_box.x + 6.0,
                cfg_box.y + 24.0,
                0.54,
                ACCENT_GOLD,
            );
        } else {
            label(
                lang.text("5 Zones · Free Practice", "五区自由练习"),
                cfg_box.x + 6.0,
                cfg_box.y + 24.0,
                0.54,
                ACCENT_GOLD,
            );
        }
        let watching = my_slot_info.is_some_and(|s| s.spectator);
        if rpg_button(
            Rect::new(rx + 4., cfg_box.y + 136., rw - 8., 17.),
            if watching {
                lang.text("Play","返回参战")
            } else {
                lang.text("Watch","观战席")
            },
            ButtonStyle::Ghost,
            false,
            pointer,
            click,
            &mut self.hover,
            9151,
        )
        .0 && let Some(c) = &self.client
        {
            c.send(&crate::net::protocol::ClientPacket::Spectate(!watching));
        }
        if lobby.is_host && !cfg.is_control_point() && !cfg.is_training() {
            let mode_r = Rect::new(cfg_box.right() - 52.0, cfg_box.y + 21.0, 46.0, 14.0);
            let (hm, _) = rpg_button(mode_r, lang.text("Squad","阵营"), ButtonStyle::Ghost, false, pointer, click, &mut self.hover, 9105);
            if hm {
                let count = lobby.slots.iter().filter(|s| !s.spectator).count();
                loop {
                    cfg.team_preset = (cfg.team_preset + 1) % 4;
                    if cfg.is_survival()
                        || self.preview_board.as_ref().is_none_or(|(_,_,b,_)| crate::editor::ruins::Ruin::identify(b).is_none())
                        || cfg.team_preset != 1 && cfg.team_preset != 2
                        || cfg.team_preset == 1 && count >= 4
                        || cfg.team_preset == 2 && count >= 8 { break; }
                }
                cfg_changed = true;
            }
        }

        let goal = if cfg.is_training() {
            lang.text("Free · Endless","自由练习 · 无限时长").into()
        } else if cfg.is_survival() {
            lang.text("Last alive","一命 · 最后生还").into()
        } else if cfg.is_control_point() {
            format!(
                "{} {}",lang.text("Goal","目标分"),
                crate::balance::combat_balance().cp_target_score
            )
        } else {
            format!("{} {}",lang.text("Kills","目标击杀"), cfg.target_kills)
        };
        label(&goal, cfg_box.x + 6.0, cfg_box.y + 41.0, 0.54, IVORY);
        if lobby.is_host && !cfg.is_control_point() && !cfg.survival {
            let km = Rect::new(cfg_box.right() - 52.0, cfg_box.y + 38.0, 21.0, 14.0);
            let kp = Rect::new(cfg_box.right() - 27.0, cfg_box.y + 38.0, 21.0, 14.0);
            let (hkm, _) = rpg_button(km, "-", ButtonStyle::Ghost, false, pointer, click, &mut self.hover, 9106);
            let (hkp, _) = rpg_button(kp, "+", ButtonStyle::Ghost, false, pointer, click, &mut self.hover, 9107);
            if hkm {
                cfg.target_kills = cfg.target_kills.saturating_sub(5).max(10);
                cfg_changed = true;
            }
            if hkp {
                cfg.target_kills = (cfg.target_kills + 5).min(100);
                cfg_changed = true;
            }
        }

        use crate::editor::ruins::Ruin;
        let ruin = self.preview_board.as_ref().and_then(|(_,_,b,_)| Ruin::identify(b));
        let caption = if cfg.is_training() {
            lang.text("44x44 Base", "44×44 训练基地").to_owned()
        } else {
            ruin.map_or_else(|| if lobby.custom_map.is_some() { lang.text("Custom","自制图").into() }
                else { format!("{} #{}",lang.text("Seed","随机"), cfg.seed % 1_000_000) }, |r| lang.text(match r{Ruin::Frost=>"Frost Lake",Ruin::Archipelago=>"Azure Archipelago",Ruin::Delta=>"Valley",Ruin::Moon=>"Dock",Ruin::Kiln=>"Kiln",Ruin::Bridge=>"Bridge",Ruin::Court=>"Court"},r.title()).to_owned())
        };
        label(&caption, cfg_box.x + 6., cfg_box.y + 58., 0.50, TEXT_SECONDARY);
        if lobby.is_host && !cfg.is_training() {
            let pick = Rect::new(cfg_box.right()-93., cfg_box.y+55., 39., 14.);
            if rpg_button(pick, lang.text("Map >","预设 >"), ButtonStyle::Ghost, false, pointer, click, &mut self.hover, 9160).0
                && let Some(c) = &mut self.client {
                let next=if cfg.is_survival() {match ruin{Some(Ruin::Archipelago)=>Ruin::Frost,Some(Ruin::Frost)=>Ruin::Delta,_=>Ruin::Archipelago}}else{Ruin::next(ruin).unwrap_or(Ruin::Kiln)};
                if matches!(next,Ruin::Delta|Ruin::Archipelago|Ruin::Frost) && !c.valley_v2 {
                    c.last_error=Some("尚未确认新版河谷支持，请重试或更新房主服务端".into());
                } else { c.send(&crate::net::protocol::ClientPacket::HostSetCustomMap(next.packet())); }
            }
        }
        if lobby.is_host && !cfg.survival {
            let sr = Rect::new(cfg_box.right() - 52.0, cfg_box.y + 55.0, 46.0, 14.0);
            let (hs, _) = rpg_button(sr, lang.text("Random","随机图"), ButtonStyle::Ghost, false, pointer, click, &mut self.hover, 9108);
            if hs {
                cfg.seed = cfg.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                cfg_changed = true;
            }
        }

        if cfg_changed {
            if let Some(c) = &self.client {
                c.host_set_config(cfg);
            }
            audio.play_ui_sfx(UiSfx::Click, now);
        }

        // Host Add Bot picker
        if cfg.is_training() {
            label(lang.text("Dummies + Sparring AI", "含3靶场假人 + 2陪练AI"), cfg_box.x + 8., cfg_box.y + 80., 0.54, ACCENT_GOLD);
            label(lang.text("All loot auto-replenishes", "军械库全物资自动刷新"), cfg_box.x + 8., cfg_box.y + 96., 0.50, TEXT_SECONDARY);
        } else if cfg.is_survival() {
            let guard_count = if matches!(ruin,Some(Ruin::Archipelago|Ruin::Frost)){crate::editor::delta::Survey::Archipelago.towns().len()}else{self
                .client
                .as_ref()
                .and_then(|c| c.download.profile.as_deref())
                .map_or_else(
                    || crate::editor::combat::guards::total(&crate::profile::local()),
                    |p| crate::editor::combat::guards::total(&p.guards),
                )};
            label(
                lang.text("Solo/Squad · Players + Guards", "支持单/多排 · 玩家与守卫"),
                cfg_box.x + 6.,
                cfg_box.y + 72.,
                0.50,
                ACCENT_GOLD,
            );
            let sum_card = Rect::new(cfg_box.x + 5., cfg_box.y + 84., cfg_box.w - 10., 46.);
            draw_flat_panel(sum_card, SURFACE_1, BORDER_SUBTLE);
            let summary_rows = [
                (lang.text("Format", "排位"), preset_name.to_owned(), TEXT_PRIMARY),
                (lang.text("Zone", "安全区"), lang.text("6 phases + Airdrops", "6 阶段缩圈 · 空投霜降").to_owned(), TEXT_SECONDARY),
                (lang.text("Guards", "当前守卫"), format!("{guard_count}"), SEMANTIC_OK),
            ];
            for (i, (k, v, vc)) in summary_rows.into_iter().enumerate() {
                let sy = sum_card.y + 5. + i as f32 * 13.5;
                label(k, sum_card.x + 5., sy, 0.50, TEXT_SECONDARY);
                let vsc = ((sum_card.w - 50.) / width(&v, 1.).max(1.)).min(0.50);
                label(&v, sum_card.right() - 5. - width(&v, vsc), sy, vsc, vc);
            }
        } else if lobby.is_host {
            draw_accent_divider(
                cfg_box.x + 6.0,
                cfg_box.y + 73.0,
                cfg_box.w - 12.0,
                HAIRLINE,
            );
            let bot_name = crate::view::short_bot_label(bot_preset_name(self.selected_bot_preset));
            label(&format!("AI  {bot_name}"), cfg_box.x + 6.0, cfg_box.y + 77.0, 0.52, GOLD);
            let bp = Rect::new(cfg_box.x + 6.0, cfg_box.y + 90.0, 22.0, 15.0);
            let bn = Rect::new(cfg_box.x + 31.0, cfg_box.y + 90.0, 22.0, 15.0);
            let ba = Rect::new(cfg_box.x + 58.0, cfg_box.y + 90.0, cfg_box.w - 64.0, 15.0);
            let (hbp, _) = rpg_button(bp, "", ButtonStyle::Ghost, false, pointer, click, &mut self.hover, 9109);
            let (hbn, _) = rpg_button(bn, "", ButtonStyle::Ghost, false, pointer, click, &mut self.hover, 9110);
            draw_micro_icon(MicroIcon::ChevronLeft, bp.center(), if bp.contains(pointer) { ACCENT_GOLD } else { TEXT_PRIMARY });
            draw_micro_icon(MicroIcon::ChevronRight, bn.center(), if bn.contains(pointer) { ACCENT_GOLD } else { TEXT_PRIMARY });
            let (hba, _) = rpg_button(ba, lang.text("+ AI","+ 添加 AI"), ButtonStyle::Primary, false, pointer, click, &mut self.hover, 9111);
            let total_bots = bot_preset_count().max(1);
            if hbp {
                self.selected_bot_preset = ((usize::from(self.selected_bot_preset) + total_bots - 1) % total_bots) as u8;
                audio.play_ui_sfx(UiSfx::Click, now);
            }
            if hbn {
                self.selected_bot_preset = ((usize::from(self.selected_bot_preset) + 1) % total_bots) as u8;
                audio.play_ui_sfx(UiSfx::Click, now);
            }
            if hba {
                let team = (lobby.slots.len() as u8) % 4;
                if let Some(c) = &self.client {
                    c.host_add_bot(self.selected_bot_preset, team);
                }
                audio.play_ui_sfx(UiSfx::Click, now);
            }
        } else {
            label(lang.text("Waiting for host","等待房主配置并开始对局..."), cfg_box.x + 8.0, cfg_box.y + 80.0, 0.54, MUTED);
        }

        if lobby.is_host && !cfg.survival {
            let y = cfg_box.y + 112.;
            let btn = |x, w| Rect::new(rx + x, y, w, 17.);
            if rpg_button(
                btn(3., 47.),
                lang.text("Edit","编辑地图"),
                ButtonStyle::Ghost,
                false,
                pointer,
                click,
                &mut self.hover,
                9152,
            )
            .0
            {
                let mut ed = Box::new(crate::editor::Editor::new_online());
                if let Some((_, _, board, points)) = &self.preview_board {
                    let mut setup = ed.setup();
                    setup.board = *board;
                    setup.seed = lobby.config.seed;
                    setup.slots.fill(Slot::empty(ivec2(0, 0)));
                    for (i, &tile) in points.iter().take(MAX_SLOTS).enumerate() {
                        setup.slots[i] = Slot {
                            tile,
                            role: if i == 0 {
                                Role::Human
                            } else {
                                Role::Bot(Level::Hard)
                            },
                            weapon: WeaponKind::Carbine,
                            armor: ArmorLevel::Lv1,
                        };
                    }
                    setup.fog_of_war = lobby.config.fog_of_war;
                    setup.rules.play_mode = if lobby.config.control_point { PlayMode::ControlPoint } else { PlayMode::TeamDeathmatch };
                    setup.rules.team_preset = team_preset_from_u8(lobby.config.team_preset);
                    setup.rules.spawn_point_count =
                        lobby.config.map_players.clamp(4, crate::editor::combat::guards::FIRST as u8);
                    setup.config.target_kills = lobby.config.target_kills;
                    setup.config.crate_interval = lobby.config.crate_interval;
                    setup.config.crate_count = lobby.config.crate_count;
                    if let Some(d) = lobby.custom_map.as_ref().and_then(|m| m.deployment.as_ref()) {
                        setup.rules.human_throwable = d.throwable;
                        setup.rules.zone_count = d.zone_count;
                        setup.config.crate_pool = d.crate_pool;
                        for (i, &(w, armor, team)) in d.positions.iter().enumerate() {
                            setup.slots[i].weapon = w;
                            setup.slots[i].armor = armor;
                            setup.rules.teams[i] = team;
                        }
                    }
                    ed.load_setup(setup);
                }
                self.map_editor = Some(ed);
            }
            if rpg_button(
                btn(52., rw - 77.),
                &format!("{} {}",lang.text("Load","导入布置"), self.preset + 1),
                ButtonStyle::Ghost,
                false,
                pointer,
                click,
                &mut self.hover,
                9153,
            )
            .0
            {
                match crate::editor::preset::load(self.preset) {
                    Ok(setup) => self.upload_setup(setup),
                    Err(_) => {
                        if let Some(c) = self.client.as_mut() {
                            c.last_error = Some("无法读取该布置".into());
                        }
                    }
                }
            }
            let preset_next_r = btn(rw - 23., 20.);
            let preset_next_hit = rpg_button(
                preset_next_r,
                "",
                ButtonStyle::Ghost,
                false,
                pointer,
                click,
                &mut self.hover,
                9154,
            )
            .0;
            draw_micro_icon(
                MicroIcon::ChevronRight,
                preset_next_r.center(),
                if preset_next_r.contains(pointer) { ACCENT_GOLD } else { TEXT_PRIMARY },
            );
            if preset_next_hit
            {
                self.preset = (self.preset + 1) % crate::editor::preset::COUNT;
            }
            if ruin.is_none() && lobby.custom_map.is_some() && self.client.as_ref().is_none_or(|c| c.last_error.is_none()) {
                label_shadow(lang.text("Applied · Room assigns roles, mode sets gear","布置已应用 · 角色按房间分配，护甲和装备遵循模式规则"), panel.x + 8., panel.bottom() - 10., 0.48, GOLD);
            }
        }
        // Start button (Host only) with live ready counter
        let start_r = Rect::new(rx, cfg_box.bottom() + 6.0, rw, 24.0);
        if lobby.is_host {
            let active_humans: Vec<_> = lobby.slots.iter().filter(|s| s.is_human && !s.spectator).collect();
            let ready_count = active_humans.iter().filter(|s| s.ready).count();
            let total_humans = active_humans.len();
            let all_ready = ready_count == total_humans;
            let start_lbl = if !all_ready {
                format!(
                    "{} ({ready_count}/{total_humans} {})",
                    lang.text("Start", "开始游戏"),
                    lang.text("Ready", "就绪")
                )
            } else if lobby.config.is_training() {
                lang.text("Start Training", "开始训练").to_owned()
            } else {
                lang.text("Start", "开始联机对局").to_owned()
            };
            let (hit_start, sfx) = rpg_button(
                start_r,
                &start_lbl,
                ButtonStyle::Hero,
                false,
                pointer,
                click,
                &mut self.hover,
                9112,
            );
            if let Some(s) = sfx {
                audio.play_ui_sfx(s, now);
            }
            if self.lan.is_some() && all_ready
                && let Some(c) = &mut self.client
                && c.last_error.as_deref() == Some("请等待来宾准备")
            {
                c.last_error = None;
            }
            if hit_start {
                if !all_ready {
                    self.unready_flash_until = now + 2.2;
                    audio.play_ui_sfx(UiSfx::Cancel, now);
                } else if let Some(c) = &self.client {
                    c.host_start_match();
                }
            }
        } else if !watching {
            let caption = if ready { lang.text("Unready","取消准备") } else { lang.text("Ready","准备") };
            if rpg_button(start_r, caption, ButtonStyle::Hero, false, pointer, click, &mut self.hover, 9176).0
                && let Some(c) = &self.client
            {
                c.update_player(skin_to_u8(self.selected_skin), None, !ready);
            }
        } else {
            draw_flat_panel(start_r, SURFACE_2, BORDER_SUBTLE);
            label(lang.text("Waiting for host","等待房主发车..."), start_r.x + 28.0, start_r.y + 8.0, 0.62, TEXT_SECONDARY);
        }

        if let Some(err) = self.client.as_ref().and_then(|c| c.last_error.as_deref()) {
            label_shadow(err, panel.x + 12.0, panel.bottom() - 12.0, 0.54, CORAL);
        }

        OnlineOutcome::Stay
    }

    #[allow(clippy::too_many_arguments)]
    fn update_and_draw_match(
        &mut self,
        pointer: Vec2,
        dt: f32,
        now: f32,
        settings: &AppSettings,
        hero: &HeroArt,
        weapons: &WeaponSprites,
        gear: &GearSprites,
        fog_renderer: &mut crate::view::FogRenderer,
        audio: &mut GameAudio,
        canvas_camera: &mut Camera2D,
        base_zoom: Vec2,
        canvas_center: Vec2,
    ) -> OnlineOutcome {
        let Some(ms) = self.match_state.as_mut() else {
            return OnlineOutcome::Stay;
        };

        if !ms.pause_open && is_key_pressed(KeyCode::Escape) {
            if ms.atlas.is_open() {
                ms.atlas.close();
            } else if ms.inventory.open {
                ms.inventory.close(&mut ms.game);
            } else {
                ms.pause_open = true;
            }
            audio.play_ui_sfx(UiSfx::Click, now);
        }

        let snap_opt = ms.last_snapshot.clone();
        let ls = ms.init.local_slot;
        let ls_idx = usize::from(ls);
        let local_fighter = ms.fighters.get(ls_idx).and_then(|f| f.as_ref()).map(|f| f.last);
        let is_prep = snap_opt.as_ref().is_some_and(|s| s.prep_timer > 0.0);
        let match_ended = snap_opt.as_ref().is_some_and(|s| s.match_ended);
        let flying = !ms.init.spectator && ms.game.battle.as_ref().is_some_and(|b|b.airborne(ls_idx));
        let is_alive = !is_prep && local_fighter.is_some_and(|f| f.hp > 0.0);
        let needs_respawn_ui = !ms.init.spectator
            && !match_ended
            && (is_prep || (!ms.init.config.is_survival() && !is_alive));

        let queue_state = |next_input, inventory_pending| {
            let lf = local_fighter?;
            Some((lf.hp, crate::action_queue::Authority {
                next_input,
                acknowledged: snap_opt.as_ref()?.ack_input_seq,
                inventory_pending,
                reloading: lf.flags & F_RELOADING != 0,
            }))
        };
        audio.air(&ms.game);
        ms.inventory.online = true;
        ms.inventory.actions.configure(settings.action_queue);
        if flying || !is_alive || ms.pause_open || match_ended {
            ms.inventory.close(&mut ms.game);
        } else if settings.keybinds.is_pressed(BindAction::Inventory)
            || default_alias(settings, BindAction::Inventory, KeyCode::Tab, KeyCode::I)
            || (!ms.inventory.open && settings.keybinds.is_pressed(BindAction::Interact)
                && ms.game.battle.as_ref().is_some_and(|b|b.nearby_airdrop(ms.game.player.pos)))
        {
            ms.inventory.toggle(&mut ms.game);
        }
        let (show_map,pointer)=ms.atlas.update(!ms.inventory.open && !ms.pause_open && !needs_respawn_ui && !match_ended,
            settings.keybinds.is_pressed(BindAction::Map),
            settings.keybinds.is_down(BindAction::Attack) || settings.keybinds.is_down(BindAction::Aim),pointer);
        if show_map {show_mouse(true);}
        let waypoint = view::atlas::input(&mut ms.game, show_map, pointer, ls_idx);
        // Advance visual FX inside shadow Game & Battle (100% single-player parity)
        ms.game.time += dt;
        ms.local_hurt_flash = (ms.local_hurt_flash - dt).max(0.0);
        ms.game.carbine_effects.advance(ms.game.map, dt);
        for cue in ms.game.carbine_effects.sounds.drain(..) {
            audio.play_carbine(cue, ms.game.player.weapon, ms.local_pred_pos, now);
        }
        advance_sound_prints(&mut ms.game.sound_prints, dt);
        ms.game.player.advance_switch(dt);

        if let Some(b) = ms.game.battle.as_mut() {
            b.trails.retain_mut(|t| {
                t.age += dt;
                t.age < 0.07
            });
            b.grenades.explosions.retain_mut(|e| {
                e.remaining -= dt;
                e.remaining > 0.0
            });
        }
        ms.game.advance_feedback(dt);

        // Sample once before the camera. An open menu stops local intent,
        // not gravity or the authoritative match.
        let controlling = is_alive
            && !ms.init.spectator
            && !ms.pause_open
            && !ms.inventory.open
            && !match_ended
            && (flying || (!show_map && !ms.atlas.blocked));
        let input = if controlling {
            crate::client_app::combat_input(&settings.keybinds, false)
        } else {
            Default::default()
        };
        // Between authoritative packets advance the shared timetable in the
        // deck frame. Cap extrapolation so a lost connection cannot sail on.
        if let Some(b)=ms.game.battle.as_mut()
            && let Some(r)=b.survival.as_mut()
            && !r.boats.is_empty() && b.prep_timer<=0. && !match_ended {
            let span=dt.min((0.15-ms.deck_elapsed).max(0.));
            ms.deck_elapsed+=span;
            let piloting=r.boats.iter().any(|v|v.seats.contains(&Some(ls)));
            for v in r.boats.iter_mut().filter(|v|v.line.is_some_and(|i|i<20)){
                let old=v.deck();
                v.shuttle(span);
                let new=v.deck();
                if new==old{continue;}
                if old.holds(ms.game.player.pos) {
                    ms.game.player.pos=new.world(old.local(ms.game.player.pos));
                } else if !old.walkway(ms.game.player.pos) && b.board.water(ms.game.player.pos) && !piloting {
                    ms.game.player.pos=new.part_water(ms.game.player.pos);
                }
                for f in ms.fighters.iter_mut().flatten(){
                    if old.holds(f.target_pos){
                        f.target_pos=new.world(old.local(f.target_pos));
                        f.render_pos=new.world(old.local(f.render_pos));
                    }
                }
                for drop in &mut b.drops {
                    if old.holds(drop.pos) {
                        let target=new.world(old.local(drop.pos));
                        drop.origin+=target-drop.pos;
                        drop.pos=target;
                    }
                }
            }
            crate::editor::combat::survival::fleet::sync_decks(&mut b.board,&r.boats);
        }
        if let Some(b)=ms.game.battle.as_mut()
            && let Some(route)=b.survival.as_mut().and_then(|r|r.flight.as_mut()) {
            if flying {
                if !show_map && controlling {
                    let delta = pointer - view::airlift::FOCUS;
                    if delta.length_squared() >= 16.0 {
                        ms.last_air_aim = Some(delta.normalize());
                    }
                }
                let air_aim = ms.last_air_aim.unwrap_or_else(|| route.axis());
                ms.last_air_aim = Some(air_aim);
                let seq=self.client.as_ref().map_or(0,|c|c.input_seq.wrapping_add(1));
                ms.flight_prediction.frame(route,ls_idx,&b.board,seq,dt,
                    crate::editor::combat::survival::airlift::Stick{
                        axis:input.movement,
                        aim: Some(air_aim),
                        jump:input.jump,
                        dive:input.run,
                    });
                if let Some(a)=route.rider(ls_idx) {
                    ms.local_pred_pos=a.pos();
                    ms.game.player.pos=a.pos();
                    ms.local_pred_height=0.;
                }
            }
        }
        let (local_moved, movement_changed) = if !flying && is_alive && !ms.init.spectator && !match_ended {
            let seq = self.client.as_ref().map_or(0, |c| c.input_seq.wrapping_add(1));
            let map = ms.game.live_map();
            let mut motion_input=input;
            ms.game.player.on_deck=ms.game.battle.as_ref().is_some_and(|b|b.vessel(ls as usize).is_some());
            if ms.game.player.on_deck{motion_input.movement=Vec2::ZERO;motion_input.jump=false;motion_input.dive=false;}
            ms.game.player.on_deck|=ms.game.battle.as_ref().is_some_and(|b|b.board.on_cruise(ms.game.player.pos));
            let result = ms.motion.advance(&mut ms.game.player, map, motion_input, seq, dt);
            ms.local_pred_pos = ms.game.player.pos;
            ms.local_pred_height = ms.game.player.height;
            result
        } else { (false, false) };

        // Interpolate remote fighters smoothly and sync them into shadow Battle
        let blend = 1.0 - (-18.0 * dt).exp();
        for (i, slot) in ms.fighters.iter_mut().enumerate() {
            if let Some(f) = slot.as_mut() {
                if i == ls_idx {
                    f.render_pos = ms.local_pred_pos;
                } else {
                    f.render_pos = f.render_pos.lerp(f.target_pos, blend);
                }
            }
        }

        // Update camera smoothly toward local player (or spectate alive teammate while dead — exact single-player!)
        let world_size = ms.game.battle.as_ref().map_or(WIDTH, |b| b.board.size());
        let my_team = ms.slot_team(ls);
        let cam_focus = if is_alive {
            ms.motion.camera_focus(ms.local_pred_pos, dt)
        } else {
            ms.fighters
                .iter()
                .enumerate()
                .find_map(|(i, slot)| {
                    let f = slot.as_ref()?;
                    (i != ls_idx
                        && f.last.hp > 0.0
                        && (ms.init.config.is_survival() || ms.slot_team(i as u8) == my_team))
                        .then_some(f.render_pos)
                })
                .unwrap_or(Vec2::splat(world_size * 0.5))
        };
        let eliminated = ms.init.config.is_survival()
            && !ms.init.spectator
            && !is_prep
            && !is_alive
            && !match_ended
            && snap_opt.is_some();
        if eliminated && ms.spectator_free {
            ms.spectator_free = false;
        }
        if ms.init.spectator || eliminated {
            if !ms.pause_open && !match_ended && !show_map {
                if !eliminated && (is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::V)) {
                    ms.spectator_free = !ms.spectator_free;
                }
                if is_key_pressed(KeyCode::Tab) {
                    if !ms.spectator_free
                        && let Some(b) = ms.game.battle.as_mut()
                    {
                        b.next_observer();
                    }
                    ms.spectator_free = false;
                }
            }
            if ms.init.config.is_survival() && !is_prep && !match_ended
                && let Some(b) = ms.game.battle.as_mut()
                && let Some(snap) = &snap_opt
            {
                let target = b.observed().filter(|_| !ms.spectator_free).map(|(i, _)| i as u8);
                if target != ms.observe_target {
                    ms.observe_target = target;
                    ms.observe_seq += 1;
                    ms.observe_retry = 0.;
                }
                if snap.observing != target {
                    b.drops.clear();
                }
                if snap.observe_ack < ms.observe_seq && now >= ms.observe_retry
                    && let Some(c) = &self.client
                {
                    c.send(&crate::net::protocol::ClientPacket::Observe {
                        match_id: ms.init.match_id, seq: ms.observe_seq, target,
                    });
                    ms.observe_retry = now + 0.12;
                }
            }
            if !ms.spectator_free {
                ms.spectator_target_zoom = 1.;
                ms.camera.zoom = 1.;
                if let Some((_, f)) = ms.game.battle.as_ref().and_then(|b| b.observed()) {
                    ms.camera = MapView::follow(ms.game.map, f.pos);
                }
            } else if !ms.pause_open && !match_ended && !show_map {
                let down = |a| u8::from(settings.keybinds.get(a).is_down()) as f32;
                let axis = vec2(
                    down(BindAction::MoveRight) - down(BindAction::MoveLeft),
                    down(BindAction::MoveDown) - down(BindAction::MoveUp),
                );
                let wheel = mouse_wheel().1;
                let notch = if wheel.abs() > 10. {
                    wheel / 120.
                } else {
                    wheel
                };
                ms.spectator_target_zoom = (ms.spectator_target_zoom
                    * 1.08f32.powf(notch.clamp(-2., 2.)))
                .clamp(0.35, 2.2);
                ms.camera.zoom +=
                    (ms.spectator_target_zoom - ms.camera.zoom) * (1. - (-10. * dt).exp());
                let boost = if settings.keybinds.is_down(BindAction::Run) {
                    1.8
                } else {
                    1.
                };
                let center = vec2(WIDTH, HEIGHT) * 0.5;
                ms.camera.offset = (ms.camera.offset
                    + center
                    + axis.normalize_or_zero() * 220. * boost * dt / ms.camera.zoom)
                    .clamp(Vec2::ZERO, Vec2::splat(world_size))
                    - center;
            }
        } else {
            crate::client_app::follow_player(
                &mut ms.camera,
                &ms.game,
                cam_focus,
                is_alive && !show_map,
                pointer,
                dt,
            );
        }
        let world_view = crate::client_app::frame_view(
            ms.camera,
            &mut ms.camera_shake,
            settings.camera_rotation,
            dt,
        );

        let mut ads_down = false;
        let mut run_down = false;
        ms.game.grenade_preview = None;
        let restricted = ms
            .game
            .battle
            .as_ref()
            .is_some_and(|b| !ms.game.player.on_deck && b.board.deep(ms.local_pred_pos))
            && (input.dive || !ms.game.player.weapon.is_some_and(crate::grenade::is_sidearm_weapon));
        let raw_fire =
            !restricted && !show_map && settings.keybinds.get(BindAction::Attack).is_down();
        if !raw_fire {
            ms.ui_holds_trigger = false;
        } else if ms.pause_open || ms.inventory.open || !is_alive || ms.ping_wheel.open {
            ms.ui_holds_trigger = true;
        }
        if flying && controlling {
            let flags=if input.jump {INPUT_JUMP} else {0} | if input.run {INPUT_RUN} else {0};
            let air_aim = ms.last_air_aim.unwrap_or(Vec2::X);
            if let Some(c)=self.client.as_mut() {
                submit_input(c,&mut ms.input_accum,dt,input.jump,NetInput{
                    waypoint,flags,move_x:(input.movement.x*100.).round() as i8,
                    move_y:(input.movement.y*100.).round() as i8,
                    aim_x: air_aim.x,
                    aim_y: air_aim.y,
                    switch_slot:255,..Default::default()
                });
            }
            ms.predicted.interrupt();
            ms.ui_holds_trigger=true;
            ms.inventory.actions.reset();
        } else if controlling {
            let kb = &settings.keybinds;
            let mv_n = input.movement;
            let run = input.run;
            let ads = kb.get(BindAction::Aim).is_down();
            let ads_pressed = kb.is_pressed(BindAction::Aim) || (ads && !ms.prev_ads_down);
            ms.prev_ads_down = ads;
            ads_down = ads;
            run_down = run;
            let trigger = Trigger::sample(
                raw_fire,
                !restricted && !show_map && kb.is_pressed(BindAction::Attack),
                ms.ui_holds_trigger || ms.ping_wheel.open,
                &mut ms.prev_fire_down,
            );
            let Trigger {
                held: fire_down,
                pressed: fire_pressed,
                released: fire_released,
            } = trigger;
            let mut reload = input.reload;
            let jump = input.jump;
            let interact = input.pick_up
                || default_alias(settings, BindAction::Interact, KeyCode::F, KeyCode::E);
            let cycle_mode = input.cycle_fire_mode;
            let drop_spare = is_key_pressed(KeyCode::G);

            // Aim world position from screen pointer + camera
            let world_pointer = world_view.world_at(pointer);

            let p = &mut ms.game.player;
            p.pos = ms.local_pred_pos;
            p.height = ms.local_pred_height;
            p.aim = ms.aim_dir;
            p.track_pointer(world_pointer, dt, 1.);
            ms.local_pred_pos = ms.game.player.pos;
            ms.aim_dir = ms.game.player.aim;

            // Team Ping Wheel (Middle-Click) & Z/X/C tactical pings (100% single-player parity)
            let mut ping_out: Option<(TeamSignal, Vec2)> = None;
            if !show_map {
                if is_mouse_button_pressed(MouseButton::Middle) {
                    ms.ping_wheel.holding = true;
                    ms.ping_wheel.hold_time = 0.0;
                    ms.ping_wheel.origin_screen = pointer;
                    ms.ping_wheel.origin_world = world_pointer;
                    ms.ping_wheel.open = false;
                    ms.ping_wheel.hovered_sector = None;
                }
                if ms.ping_wheel.holding {
                    if is_mouse_button_down(MouseButton::Middle) {
                        ms.ping_wheel.hold_time += dt;
                        if ms.ping_wheel.hold_time >= 0.18
                            || pointer.distance(ms.ping_wheel.origin_screen) >= 12.0
                        {
                            ms.ping_wheel.open = true;
                            let center = view::ping_wheel_center(ms.ping_wheel.origin_screen);
                            ms.ping_wheel.hovered_sector =
                                view::ping_wheel_sector_from_delta(pointer - center);
                        }
                    } else {
                        if ms.ping_wheel.open {
                            if let Some(sec) = ms.ping_wheel.hovered_sector {
                                ping_out = Some((
                                    view::PING_WHEEL_SECTORS[sec],
                                    ms.ping_wheel.origin_world,
                                ));
                                audio.play_ui_sfx(UiSfx::Confirm, now);
                            }
                        } else if now - ms.ping_wheel.last_click_time <= 0.34 {
                            ping_out = Some((TeamSignal::FocusTarget, ms.ping_wheel.origin_world));
                            ms.ping_wheel.last_click_time = -10.0;
                            audio.play_ui_sfx(UiSfx::Confirm, now);
                        } else {
                            ping_out = Some((TeamSignal::EnemySpotted, ms.ping_wheel.origin_world));
                            ms.ping_wheel.last_click_time = now;
                            audio.play_ui_sfx(UiSfx::Click, now);
                        }
                        ms.ping_wheel.holding = false;
                        ms.ping_wheel.open = false;
                        ms.ping_wheel.hovered_sector = None;
                    }
                }
                if is_key_pressed(KeyCode::Z) {
                    ping_out = Some((TeamSignal::EnemySpotted, world_pointer));
                    audio.play_ui_sfx(UiSfx::Click, now);
                } else if is_key_pressed(KeyCode::X) {
                    ping_out = Some((TeamSignal::NeedBackup, ms.local_pred_pos));
                    audio.play_ui_sfx(UiSfx::Click, now);
                } else if is_key_pressed(KeyCode::C) && !input.dive {
                    ping_out = Some((TeamSignal::PushZone, world_pointer));
                    audio.play_ui_sfx(UiSfx::Click, now);
                }
            }

            // 4-slot loadout switching (1/2/3/4 + Mouse Wheel scroll — exact single-player!)
            let mut switch_slot = 255u8;
            if kb.is_pressed(BindAction::Slot1) {
                switch_slot = 0;
            } else if kb.is_pressed(BindAction::Slot2) {
                switch_slot = 1;
            } else if kb.is_pressed(BindAction::Slot3) {
                switch_slot = 2;
            } else if kb.is_pressed(BindAction::Slot4) {
                switch_slot = 3;
            }
            ms.game.player.scroll_cooldown = (ms.game.player.scroll_cooldown - dt).max(0.);
            if switch_slot == 255 && !ms.ping_wheel.open && ms.game.player.scroll_cooldown <= 0. {
                let wheel = mouse_wheel().1;
                let dir = if wheel > 0.01 { -1i32 } else if wheel < -0.01 { 1i32 } else { 0 };
                if dir != 0 {
                    let cur = ms.game.player.loadout.active as i32;
                    for step in 1..=4 {
                        let cand = (cur + dir * step).rem_euclid(4) as usize;
                        if ms.game.player.loadout.slots[cand].is_some() {
                            if cand != cur as usize {
                                switch_slot = cand as u8;
                                ms.game.player.scroll_cooldown = 0.24;
                            }
                            break;
                        }
                    }
                }
            }
            let action_seq = self.client.as_ref().map_or(0, |c| c.input_seq.wrapping_add(1));
            let mut discrete = crate::game::Controls {
                reload,
                switch_slot: (switch_slot < 4).then_some(switch_slot as usize),
                ..Default::default()
            };
            if let Some((hp, net)) = queue_state(action_seq, !ms.pending_inventory.is_empty())
                && let Some(action) = ms.inventory.actions.update(
                    &ms.game, settings, &mut discrete, !ms.ping_wheel.open, hp, Some(net),
                )
            {
                ms.inventory_seq += 1;
                ms.pending_inventory.push_back((ms.inventory_seq, action));
                ms.resend_at = 0.;
            }
            reload = discrete.reload;
            switch_slot = discrete.switch_slot.map_or(255, |i| i as u8);
            let p = &mut ms.game.player;
            if switch_slot < 4 {
                p.save_active_ammo();
                if p.loadout.select_slot(switch_slot as usize) {
                    ms.motion.cancel_recoil();
                    p.start_switch();
                    p.apply_active_slot(false);
                    p.sync_inventory_reserve();
                    p.grenade_hand.reset();
                    ms.predicted.interrupt();
                    ms.predicted.selection = action_seq;
                    ms.predicted.reload = 0;
                    ms.predicted.local_reload = false;
                }
            }
            // Exact single-player grenade in-hand aiming, pin-pull, cooking & parabolic arc preview!
            let active_throw = ms.game.player.active_throwable().map(|(gk, _)| gk);
            let mut throw_now = false;
            let mut throw_kind = 0u8;
            if let Some(gk) = active_throw.filter(|_| !restricted && !ms.game.player.is_switching())
            {
                let gev = ms.game.player.grenade_hand.update(
                    Some(gk),
                    fire_down,
                    fire_released,
                    ads_pressed,
                    dt,
                );
                if gev.pin_pull_started {
                    audio.play_cue(SoundCue::GrenadePinPull, ms.local_pred_pos, now);
                }
                if fire_down {
                    ms.game.grenade_preview = Some((gk, world_pointer));
                }
                if gev.threw {
                    throw_now = true;
                    throw_kind = grenade_to_u8(gk);
                    ms.game.player.grenade_hand.reset();
                }
            } else {
                ms.game.player.grenade_hand.reset();
            }

            let mut flags = crate::net::protocol::INPUT_POINTER;
            // Don't fire gun while holding throwable slot!
            if active_throw.is_some() {
                if fire_down {
                    flags |= INPUT_HELD;
                }
                if ads_pressed {
                    flags |= INPUT_ADS;
                }
            } else {
                flags |= trigger.flags();
                if ads {
                    flags |= INPUT_ADS;
                }
            }
            if reload { flags |= INPUT_RELOAD; }
            if run { flags |= INPUT_RUN; }
            if jump { flags |= INPUT_JUMP; }
            if input.dive { flags |= crate::net::protocol::INPUT_DIVE; }
            // Use the sequenced inventory channel. A one-frame F/E press must
            // survive a dropped input or a newer movement packet overtaking it.
            if interact {
                ms.inventory_seq += 1;
                ms.pending_inventory.push_back((
                    ms.inventory_seq,
                    crate::inventory_action::InventoryAction::Interact,
                ));
                ms.resend_at = 0.;
            }
            if cycle_mode {
                flags |= INPUT_CYCLE_MODE;
                let p = &mut ms.game.player;
                match p.weapon {
                    Some(WeaponKind::Shotgun) => {
                        p.shotgun.fire_control.cycle(p.shotgun.settings);
                    }
                    Some(WeaponKind::Crossbow) => {
                        p.crossbow.fire_control.cycle(p.crossbow.settings);
                    }
                    Some(w) if w.magazine_fed() => {
                        p.carbine.fire_control.cycle(p.carbine.settings);
                    }
                    _ => {}
                }
                view::trigger_fire_mode_toast(&ms.game);
            }
            if drop_spare { flags |= INPUT_DROP_SPARE; }
            if throw_now { flags |= INPUT_HAS_THROW; }
            let (ping_signal, ping_x, ping_y) = if let Some((sig, ppos)) = ping_out {
                flags |= INPUT_HAS_PING;
                (team_signal_to_u8(sig), ppos.x, ppos.y)
            } else {
                (0, 0.0, 0.0)
            };

            let has_edge = movement_changed
                || ads_pressed
                || fire_pressed
                || fire_released
                || reload
                || jump
                || interact
                || cycle_mode
                || drop_spare
                || switch_slot < 4
                || throw_now
                || ping_out.is_some();
            if let Some(c) = self.client.as_mut() {
                submit_input(
                    c,
                    &mut ms.input_accum,
                    dt,
                    has_edge,
                    NetInput {
                        waypoint,
                        seq: 0,
                        ack_event_id: 0,
                        move_x: (mv_n.x * 100.0).round().clamp(-100.0, 100.0) as i8,
                        move_y: (mv_n.y * 100.0).round().clamp(-100.0, 100.0) as i8,
                        aim_x: ms.aim_dir.x,
                        aim_y: ms.aim_dir.y,
                        flags,
                        switch_slot,
                        switch_seq: 0,
                        throw_kind,
                        throw_tx: world_pointer.x,
                        throw_ty: world_pointer.y,
                        ping_signal,
                        ping_x,
                        ping_y,
                        jump_seq: 0,
                        ..Default::default()
                    },
                );
            }

            use crate::net::protocol::MechanicalCue;
            // Local frame clock, independent of UDP cadence and snapshot age.
            let p = &mut ms.game.player;
            if p.is_switching()
                || ms.ping_wheel.open
                || ms.ui_holds_trigger
                || cycle_mode
                || drop_spare
                || interact
            {
                ms.predicted.interrupt();
            } else if let Some(w) = p.weapon {
                // Only advance the held pose. Discard any returned attack:
                // projectiles, possession and contact belong to the server.
                if matches!(
                    w,
                    WeaponKind::Dagger | WeaponKind::Saber | WeaponKind::Spear
                ) {
                    use crate::weapon_settings::{MeleeField, Module};
                    if fire_down || fire_pressed || ads {
                        ms.predicted.melee_until = now + 0.35;
                    }
                    let swing = if matches!(w, WeaponKind::Dagger | WeaponKind::Saber) {
                        let profile = p.profiles.melee(w);
                        let was = p.dagger.is_thrusting();
                        if p.dagger_throw.advance_throw(dt, fire_pressed, ads, profile,
                            crate::weapon::DAGGER_TIP_FROM_GRIP).is_some() {
                            p.dagger = Default::default();
                        } else if profile.enabled(Module::Thrust) {
                            p.dagger.advance_blade(
                                dt * 100. / profile.value(MeleeField::ThrustTime),
                                fire_down,
                                w == WeaponKind::Saber,
                            );
                        }
                        (!was && p.dagger.is_thrusting()).then_some((MechanicalCue::DaggerSwing, SoundCue::DaggerSwing))
                    } else {
                        let was = p.spear.is_thrusting();
                        let _ = p.spear.advance_configured(dt, fire_down, fire_pressed, ads, p.profiles.spear);
                        (!was && p.spear.is_thrusting()).then_some((MechanicalCue::SpearThrust, SoundCue::SpearThrust))
                    };
                    if let Some((cue, sound)) = swing {
                        ms.predicted.cue(cue, now);
                        audio.play_cue(sound, p.pos, now);
                    }
                }
                if reload {
                    let started = match w {
                        WeaponKind::Shotgun => {
                            p.shotgun.start_reload();
                            p.shotgun.loading()
                        }
                        WeaponKind::Crossbow => p.crossbow.begin_reload(),
                        _ if w.magazine_fed() => p.carbine.start_reload(),
                        _ => false,
                    };
                    if started {
                        ms.predicted.interrupt();
                        ms.predicted.reload = action_seq;
                        ms.predicted.local_reload = true;
                        if w.magazine_fed() {
                            ms.predicted.cue(MechanicalCue::ReloadStart, now);
                            audio.play_carbine(CarbineSound::ReloadStart, Some(w), p.pos, now);
                        }
                    }
                }
                match ms.predicted.sample_gun(
                    &mut ms.game,
                    &mut ms.motion,
                    &mut ms.flights,
                    ms.init.seed,
                    ms.init.local_slot,
                    action_seq,
                    now,
                    ms.aim_dir,
                    trigger,
                ) {
                    GunFeedback::Shot => {
                        ms.shot_feedback(w);
                        play_local_shot(
                            audio,
                            w,
                            ms.game.player.loadout.active_attachments().is_suppressed(),
                            ms.local_pred_pos,
                            now,
                        );
                    }
                    GunFeedback::Dry => {
                        audio.play_cue(SoundCue::CarbineDryFire, ms.game.player.pos, now)
                    }
                    GunFeedback::None => {}
                }
            }
        } else {
            ms.predicted.interrupt();
            if let Some(c) = self.client.as_mut() {
                c.send_input(NetInput {
                    waypoint,
                    aim_x:ms.aim_dir.x,aim_y:ms.aim_dir.y,
                    flags: crate::net::protocol::INPUT_BLOCKED,
                    switch_slot: 255,
                    ..Default::default()
                });
            }
            ms.prev_fire_down = false;
            ms.prev_ads_down = false;
            ms.ping_wheel.holding = false;
            ms.ping_wheel.open = false;
            ms.ping_wheel.hovered_sector = None;
            ms.game.player.grenade_hand.reset();
        }

        // Sync interpolated fighters into shadow Battle & shadow Player every frame
        if let Some(b) = ms.game.battle.as_mut() {
            for i in 0..MAX_SLOTS {
                if let (Some(interp), Some(bf)) = (ms.fighters[i].as_ref(), b.fighters[i].as_mut()) {
                    let nf = interp.last;
                    bf.cover.hidden = nf.flags & crate::net::protocol::F_CONCEALED != 0;
                    let arm = snapshot_armor(&nf);
                    let thr = (nf.throwable_kind < 3 && nf.throwable_count > 0)
                        .then(|| (grenade_from_u8(nf.throwable_kind), nf.throwable_count));
                    // Deck and passenger share the same authoritative transform, even on spectator clients.
                    let seat=b.survival.iter().flat_map(|r|&r.boats).find_map(|v|v.seats.iter().position(|s|*s==Some(i as u8)).map(|k|v.seat(k)));
                    let pos = seat.unwrap_or(if i == ls_idx { ms.local_pred_pos } else { interp.render_pos });
                    let aim = if i == ls_idx { ms.aim_dir } else { interp.aim };
                    bf.apply_net_visual(
                        pos,
                        aim,
                        nf.hp,
                        if i == ls_idx { ms.local_pred_height } else { nf.lift },
                        weapon_from_u8(nf.weapon),
                        thr,
                        arm,
                        nf.flags & F_RUNNING != 0,
                        nf.flags & F_BURNING != 0,
                        nf.flags & F_IN_SMOKE != 0,
                        nf.flags & F_INVULN != 0,
                        dt,
                        &ms.tuning,
                        &ms.profiles,
                    );
                    if i >= crate::editor::combat::guards::FIRST && b.rules.battle().guards {
                        b.slot_skins[i] = skin_from_u8(nf.guard_skin);
                        bf.patrol.radio = nf.radio;
                        bf.patrol.treating = nf.treating;
                        bf.patrol.hp = nf.guard_hp;
                    }
                    bf.patrol.percent = nf.alert_percent;
                    bf.patrol.alert = nf.alert;
                    bf.diving = nf.diving;
                    bf.oxygen = nf.oxygen;
                    bf.sync_remote_arm(&nf);
                    bf.remote_pose = Some(crate::weapon::HeldPose {
                        offset: vec2(nf.pose[0], nf.pose[1]),
                        direction: vec2(nf.pose[2], nf.pose[3]),
                    });
                    bf.loadout = match nf.held {
                        Some(SlotItem::Weapon(w)) => {
                            let mut loadout = Loadout::single_weapon(w);
                            if let Some(entry) = &mut loadout.slots[loadout.active] {
                                entry.attachments = nf.held_attachments;
                            }
                            loadout
                        }
                        Some(SlotItem::Throwable(g)) => {
                            let mut loadout = Loadout::empty();
                            loadout.active = crate::grenade::SLOT_THROWABLE;
                            loadout.slots[loadout.active] =
                                Some(crate::grenade::SlotEntry::throwable(g, nf.throwable_count));
                            loadout
                        }
                        None => Loadout::empty(),
                    };
                } else if let Some(bf) = b.fighters[i].as_mut() {
                    bf.hp = 0.;
                }
            }
        }

        // Sync shadow Player (exact single-player draw_player, HUD, aim pose, reload reticle, smoke veil)
        if let Some(lf) = local_fighter {
            let airborne = ms.local_pred_height > 0.2;
            let p = &mut ms.game.player;
            p.pos = ms.local_pred_pos;
            p.aim = ms.aim_dir;
            if ms.aim_dir.x.abs() > 0.12 {
                p.facing_left = ms.aim_dir.x < 0.0;
            }
            p.height = ms.local_pred_height;
            p.health = ((lf.hp / max_hp()).clamp(0.0, 1.0) * f32::from(MAX_HEALTH)).ceil() as u8;
            p.armor = snapshot_armor(&lf);
            p.diving=lf.diving; p.oxygen=lf.oxygen;
            if lf.held.is_none() {p.weapon=None;}
            // Brief hurt flash only (spawn invuln shield is rendered from `b.human().invuln_timer`!)
            p.invulnerable = ms.local_hurt_flash;
            p.burn.remaining = if lf.flags & F_BURNING != 0 { 0.5 } else { 0.0 };
            if p.burn.is_burning() {
                p.carbine.cancel_reload();
                p.shotgun.cancel_reload();
                p.crossbow.cancel_reload();
            }
            p.in_smoke = lf.flags & F_IN_SMOKE != 0;
            p.smoke_blind = if p.in_smoke { (p.smoke_blind + dt * 3.0).min(1.0) } else { (p.smoke_blind - dt * 2.5).max(0.0) };

            let target_veil = if p.in_smoke { 1.0 } else { 0.0 };
            ms.game.smoke_veil += (target_veil - ms.game.smoke_veil) * (1.0 - (-6.0 * dt).exp());

            // Advance weapon aim/reload visuals smoothly so spread arc & reload reticle match single-player
            let moving = local_moved;
            if p.weapon.is_some_and(WeaponKind::magazine_fed) {
                p.carbine.aim.set_movement(moving, run_down && !ads_down);
                let aim_time = p.carbine.settings[Field::AimTime];
                p.carbine.aim.advance(
                    dt,
                    ads_down
                        && !p.burn.is_burning()
                        && !p.is_switching()
                        && lf.flags & F_RELOADING == 0,
                    airborne,
                    aim_time,
                );
                let _ = p.carbine.advance(dt);
            } else if p.weapon == Some(WeaponKind::Crossbow) {
                p.crossbow.aim.set_movement(moving, run_down && !ads_down);
                p.crossbow.aim.advance(
                    dt,
                    ads_down
                        && !p.burn.is_burning()
                        && !p.is_switching()
                        && lf.flags & F_RELOADING == 0,
                    airborne,
                    p.crossbow.settings[Field::AimTime],
                );
                let _ = p.crossbow.advance(dt, ms.aim_dir, false, false, false);
            } else if p.weapon == Some(WeaponKind::Shotgun) {
                p.shotgun.aim.set_movement(moving, run_down && !ads_down);
                let aim_time = p.shotgun.settings[Field::AimTime];
                p.shotgun.aim.advance(
                    dt,
                    ads_down
                        && !p.burn.is_burning()
                        && !p.is_switching()
                        && lf.flags & F_RELOADING == 0,
                    airborne,
                    aim_time,
                );
                let _ = p.shotgun.advance(dt);
            }
            ms.game.health_trail = ms
                .game
                .health_trail
                .lerp((lf.hp / max_hp()).clamp(0.0, 1.0), 1.0 - (-8.0 * dt).exp());
        }

        // Refresh exact single-player FogOfWar
        ms.game.refresh_fog();

        // === WORLD RENDER and screen-space HUD ===
        let binds = settings.keybinds;
        use crate::menu::config::InputBind;
        let interact = binds.get(BindAction::Interact);
        ms.game.online_interact = Some(
            if interact == InputBind::Key(KeyCode::F)
                && !BindAction::ALL
                    .into_iter()
                    .any(|a| binds.get(a) == InputBind::Key(KeyCode::E))
            {
                "F/E"
            } else {
                interact.label(settings.language)
            },
        );
        let aiming_live =
            is_alive && !ms.pause_open && !ms.inventory.open && !match_ended && !show_map;
        let cursor = aiming_live.then_some(pointer);
        show_mouse(!aiming_live);

        let bolts = ms.game.crossbow_bolts.len();
        let throws = ms.game.training_throws.len();
        ms.flights.draw_frame(&mut ms.game, dt, ms.init.local_slot);
        crate::menu::widgets::set_hud_overlay_state(
            ms.inventory.open && !ms.pause_open && !match_ended && is_alive,
            show_map,
        );
        view::draw_match(
            canvas_camera,
            base_zoom,
            canvas_center,
            hero,
            gear,
            fog_renderer,
            &ms.game,
            weapons,
            ms.pause_open,
            (cursor, pointer),
            world_view,
            settings.language,
            (show_map, &settings.keybinds),
            &ms.ping_wheel,
            (ms.init.spectator && ms.spectator_free, ms.camera.zoom),
            &mut ms.minimap_cache,
            ms.result_ui,
        );

        ms.game.crossbow_bolts.truncate(bolts);
        ms.game.training_throws.truncate(throws);
        // Subtle top-center online room & ping pill (or Training Base zone pill)
        let ping_ms = self.client.as_ref().map_or(0, |c| c.ping_ms);
        let pill_txt = if ms.init.config.is_training() {
            let zone_idx = crate::editor::combat::facility::zone(ms.local_pred_pos).min(4);
            let zone_en = ["Armory", "Range", "Acoustics", "Arena", "Breach"][zone_idx];
            let zone_zh = crate::editor::combat::facility::NAMES[zone_idx];
            format!(
                "{} · {} · {}ms",
                settings.language.text(zone_en, zone_zh),
                settings.language.text("Training Base", "训练营 · 自由联机练习"),
                ping_ms
            )
        } else {
            format!("{} {} · {}ms", settings.language.text("Room", "房间"), ms.init.room_code, ping_ms)
        };
        let pw = width(&pill_txt, 0.52) + 12.0;
        let px = ((WIDTH - pw) * 0.5).round();
        draw_flat_panel(
            Rect::new(px, 3.0, pw, 11.0),
            with_alpha(SURFACE_1, 0.92),
            if ms.init.config.is_training() { with_alpha(ACCENT_GOLD, 0.55) } else { BORDER_SUBTLE },
        );
        label_shadow(&pill_txt, px + 6.0, 5.0, 0.52, if ms.init.config.is_training() { ACCENT_GOLD } else { TEXT_SECONDARY });

        ms.inventory.update_and_draw(
            &mut ms.game,
            weapons,
            gear,
            settings.language,
            pointer,
            false,
        );
        if !is_alive || match_ended {
            ms.inventory.actions.reset();
            ms.pending_inventory.clear();
            ms.predicted.interrupt();
        }
        if is_alive && !match_ended && !ms.pause_open && !ms.init.spectator {
            if ms.inventory.open && ms.inventory.outgoing.is_none()
                && let Some((hp, net)) = queue_state(0, !ms.pending_inventory.is_empty())
            {
                ms.inventory.outgoing = ms.inventory.actions.update(
                    &ms.game, settings, &mut Default::default(), false, hp, Some(net),
                );
            }
            if !show_map {
                ms.inventory.actions.draw(&ms.game, settings.language, ms.inventory.open);
            }
        }
        if let Some(action) = ms.inventory.outgoing.take() {
            ms.inventory_seq += 1;
            ms.pending_inventory.push_back((ms.inventory_seq, action));
            ms.resend_at = 0.;
        }
        if now >= ms.resend_at
            && let Some(&(seq, action)) = ms.pending_inventory.front()
            && let Some(client) = &self.client
        {
            client.send(&crate::net::protocol::ClientPacket::InventoryAction {
                match_id: ms.init.match_id,
                seq,
                action,
            });
            ms.resend_at = now + 0.12;
        }
        // Handle clicks on single-player Respawn / Prep overlay -> instant local highlight + NetPrepAction!
        let click = is_mouse_button_pressed(MouseButton::Left);
        let mut prep_action_to_send: Option<NetPrepAction> = None;
        if needs_respawn_ui && !ms.pause_open
            && let (Some(b), Some(snap)) = (ms.game.battle.as_mut(), snap_opt.as_ref())
        {
            if click {
                if ms.init.config.is_survival() || ms.init.config.is_control_point() {
                    if view::respawn_confirm_hit(b, pointer) {
                        prep_action_to_send = Some(NetPrepAction::RequestDeploy);
                    } else if let Some(choice) = view::respawn_spawn_hit(b, pointer) {
                        prep_action_to_send = Some(NetPrepAction::SelectSpawn(
                            NetSpawnChoice::from_engine(choice),
                        ));
                    } else if let Some(item) = view::shop_picker_hit(pointer) {
                        prep_action_to_send = Some(NetPrepAction::BuyShopItem(item));
                    }
                } else if let Some(wk) = view::respawn_picker_hit(pointer) {
                    let w_u8 = weapon_to_u8(wk);
                    let locked = (snap.local_locked_weapons >> u32::from(w_u8)) & 1 != 0;
                    if !locked {
                        let _ = b.set_slot_respawn_weapon(ls_idx, wk);
                        prep_action_to_send = Some(NetPrepAction::SelectWeapon(w_u8));
                        audio.play_ui_sfx(UiSfx::Click, now);
                    }
                } else if let Some(gk) = view::respawn_throwable_hit(pointer) {
                    b.set_slot_respawn_throwable(ls_idx, gk);
                    b.rules.human_throwable = gk;
                    prep_action_to_send = Some(NetPrepAction::SelectThrowable(grenade_to_u8(gk)));
                    audio.play_ui_sfx(UiSfx::Click, now);
                } else if let Some(choice) = view::respawn_spawn_hit(b, pointer) {
                    let _ = b.set_slot_spawn_choice(ls_idx, choice);
                    prep_action_to_send = Some(NetPrepAction::SelectSpawn(NetSpawnChoice::from_engine(choice)));
                    audio.play_ui_sfx(UiSfx::Click, now);
                } else if view::respawn_confirm_hit(b, pointer) {
                    prep_action_to_send = Some(NetPrepAction::RequestDeploy);
                    audio.play_ui_sfx(UiSfx::Confirm, now);
                }
            }
            let ready_now = (snap.prep_ready_mask >> u32::from(ls)) & 1 != 0;
            let has_spawn_choice = !ms.init.config.is_survival()
                || ms.deploy.point.is_some()
                || matches!(snap.local_selected_spawn, Some(NetSpawnChoice::Point(_)));
            let can_deploy = has_spawn_choice && if snap.prep_timer > 0.0 {
                !ready_now
            } else {
                snap.local_respawn_timer <= 0.0
            };
            if prep_action_to_send.is_none()
                && can_deploy
                && (is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter))
            {
                prep_action_to_send = Some(NetPrepAction::RequestDeploy);
                audio.play_ui_sfx(UiSfx::Confirm, now);
            }
        }

        // Record online match stats once per finished non-spectator, non-training match
        if match_ended
            && !ms.init.spectator
            && !ms.init.config.is_training()
            && self.recorded_match_id != ms.init.match_id
            && let Some(snap) = snap_opt.as_ref()
        {
            self.recorded_match_id = ms.init.match_id;
            let st = snap.stats.iter().find(|s| s.slot == ls);
            self.pending_match_record = Some(OnlineMatchRecord {
                won: snap.winner_team == Some(my_team),
                kills: st.map_or(0, |s| u32::from(s.eliminations)),
                deaths: st.map_or(0, |s| u32::from(s.deaths)),
                damage: st.map_or(0, |s| s.damage),
            });
        }

        let is_host = self
            .client
            .as_ref()
            .and_then(|c| c.lobby.as_ref())
            .is_some_and(|l| l.is_host);

        let mut host_return = false;

        // Match End interactions (click team rows for details + return to room / leave)
        // Left (EDIT_DEPLOYMENT): Leave Room | Right (REMATCH): Enter / Return to Room (Host) or Waiting (Guest)
        let mut exit_to_menu = false;
        if match_ended && !ms.pause_open {
            if let Some(b) = ms.game.battle.as_ref() {
                view::handle_match_result_input(
                    b,
                    &mut ms.result_ui,
                    pointer,
                    click,
                    mouse_wheel().1,
                );
            }
            let (hl, _) = rpg_button(
                view::EDIT_DEPLOYMENT,
                settings.language.text("Leave Room", "离开房间"),
                ButtonStyle::Danger,
                false,
                pointer,
                click,
                &mut self.hover,
                9402,
            );
            if hl {
                exit_to_menu = true;
            }
            if is_host {
                let (h, _) = rpg_button(
                    view::REMATCH,
                    settings.language.text("Enter / Return to Room", "回车 / 返回房间再来一局"),
                    ButtonStyle::Hero,
                    false,
                    pointer,
                    click,
                    &mut self.hover,
                    9401,
                );
                if h || is_key_pressed(KeyCode::Enter) {
                    host_return = true;
                }
            } else {
                let dots = match ((now * 2.5) as usize) % 4 {
                    0 => "",
                    1 => ".",
                    2 => "..",
                    _ => "...",
                };
                let wait_txt = format!(
                    "{}{dots}",
                    settings.language.text("Waiting for host to return", "等待房主返回房间")
                );
                let _ = rpg_button(
                    view::REMATCH,
                    &wait_txt,
                    ButtonStyle::Disabled,
                    false,
                    pointer,
                    false,
                    &mut self.hover,
                    9401,
                );
            }
        }

        if let Some(act) = prep_action_to_send
            && let Some(c) = &self.client
        {
            if ms.init.config.is_survival() {
                let point = match act {
                    NetPrepAction::SelectSpawn(NetSpawnChoice::Point(k)) => Some(k),
                    NetPrepAction::RequestDeploy => ms.deploy.point.or_else(|| {
                        snap_opt
                            .as_ref()
                            .and_then(|s| match s.local_selected_spawn {
                                Some(NetSpawnChoice::Point(k)) => Some(k),
                                _ => None,
                            })
                    }),
                    _ => None,
                };
                if let Some(point) = point {
                    ms.deploy.select(point, matches!(act, NetPrepAction::RequestDeploy));
                }
            } else {
                c.send_prep_action(act);
            }
        }
        if is_prep
            && let Some(c) = &self.client
            && let Some(packet) = ms.deploy.packet(now, ms.init.match_id)
        {
            c.send(&packet);
        }
        if host_return
            && let Some(c) = &self.client
        {
            c.host_return_lobby();
        }
        if exit_to_menu {
            if let Some(lan) = &mut self.lan {
                lan.cancel(&mut self.client, "");
            } else if let Some(c) = self.client.as_mut() {
                c.leave_room();
                c.request_room_list();
            }
            self.match_state = None;
        }
        OnlineOutcome::Stay
    }
}

fn draw_text_input_box(rect: Rect, text: &str, active: bool, now: f32) {
    draw_flat_panel(
        rect,
        SURFACE_0,
        if active { ACCENT_GOLD } else { BORDER_SUBTLE },
    );
    let cursor = if active && ((now * 2.5) as u32).is_multiple_of(2) {
        "_"
    } else {
        ""
    };
    let mut shown = format!("{text}{cursor}");
    while !shown.is_empty() && width(&shown, 0.56) > rect.w - 10.0 {
        shown.remove(0);
    }
    label(&shown, rect.x + 5.0, rect.y + (rect.h - height("A", 0.56)) * 0.5, 0.56, TEXT_PRIMARY);
}

// A v6 snapshot carries the entire unacknowledged event suffix. Pair each kill
// with the latest damage from that attacker, leaving earlier non-lethal hits intact.
fn lethal_damage_ids(events: &[crate::net::protocol::NetEvent]) -> Vec<u32> {
    let mut pending = Vec::new();
    let mut lethal = Vec::new();
    for ev in events.iter().rev() {
        match ev.kind {
            NetEventKind::Kill { killer, victim, .. } => pending.push((killer, victim)),
            NetEventKind::Damage {
                attacker,
                target,
                units,
            } if units > 0 => {
                if let Some(i) = pending.iter().position(|&pair| pair == (attacker, target)) {
                    pending.swap_remove(i);
                    lethal.push(ev.id);
                }
            }
            _ => {}
        }
    }
    lethal
}

#[cfg(test)]
mod parity_tests {
    #[test]
    fn server_authoritative_offline_cadence_and_empty_magazine() {
        for hz in [60, 120, 144] {
            let mut pred = FirePrediction::default();
            let mut settings = GunSettings::defaults(Gun::Carbine);
            settings.set(Field::AutoEnabled, 1.);
            settings.set(Field::AutoInterval, 0.1);
            let mut rounds = 12;
            for frame in 0..3*hz {
                let held = frame < hz*2;
                if pred.trigger(frame+1, frame as f32 / hz as f32, WeaponKind::Carbine,
                    FireMode::Auto, settings, rounds, held, frame == 0) {
                    assert!(held);
                    rounds -= 1;
                }
            }
            assert_eq!(rounds, 0);
            assert_eq!(pred.pending.len(), 12);
            pred.reconcile(0, 3*hz);
            assert!(pred.pending.is_empty());
            assert_eq!(pred.confirmed, 0);
        }
    }

    #[test]
    fn unified_play_prediction_tracks_server_time_across_render_stalls() {
        let w = WeaponKind::Carbine;
        let mut pred = FirePrediction::default();
        let mut settings = GunSettings::defaults(Gun::Carbine);
        settings.set(Field::AutoEnabled, 1.);
        settings.set(Field::AutoInterval, 0.1);
        assert!(pred.trigger(1, 1., w, FireMode::Auto, settings, 30, true, true));
        for seq in 2..15 {
            assert!(!pred.trigger(seq, 1., w, FireMode::Auto, settings, 30, true, false));
        }
        assert!(pred.confirm(1, w));
        pred.reconcile(1, 14);
        assert!(!pred.confirm(2, w));
        pred.observe_unpredicted(w, 1.2);
        pred.reconcile(2, 15);
        assert!(!pred.trigger(16, 1.2, w, FireMode::Auto, settings, 28, true, false));
        assert!(pred.trigger(17, 1.32, w, FireMode::Auto, settings, 28, true, false));
    }

    #[test]
    fn unified_play_lethal_feedback_only_replaces_the_final_hit() {
        use crate::net::protocol::NetEvent;
        let hit = |id| NetEvent { id, kind: NetEventKind::Damage { attacker: 0, target: 1, units: 76 } };
        let kill = NetEvent { id: 3, kind: NetEventKind::Kill {
            killer: 0, victim: 1, cause_tag: 0, cause_sub: 0, time: 2.,
        }};
        assert_eq!(lethal_damage_ids(&[hit(1), hit(2), kill, hit(4)]), [2]);
        assert!(lethal_damage_ids(&[hit(1)]).is_empty());
    }

    use super::*;
    use crate::gun_settings::{FireMode, Gun, GunSettings};

    #[test]
    fn unified_play_reconciled_pointer_survives_lift_zoom_and_letterboxing() {
        use crate::menu::config::ScaleMode;
        for size in [vec2(960., 540.), vec2(1280., 1024.), vec2(1920., 810.)] {
            let mut game = Game::for_map(Map::Combat);
            let mut motion = motion::Prediction::default();
            let (origin, scale) = crate::client_app::fit_viewport(ScaleMode::FitNearest, size);
            let mouse = origin + vec2(389., 113.) * scale;
            let mut shake = CameraShake::default();
            shake.start(1.5, 0.12);
            game.player.aim = Vec2::X;
            for tick in 0..96 {
                let dt = 1. / 60.;
                let camera = MapView {
                    offset: vec2(0.31, 0.9),
                    rotation: 0.,
                    zoom: 1.25,
                };
                let view = crate::client_app::frame_view(camera, &mut shake, true, dt);
                let pointer = (mouse - origin) / scale;
                let p = &mut game.player;
                p.pos = vec2(if tick < 48 { 230.3 } else { 238.6 }, 135.4);
                let sample = [0., 5., 15., 22., 20., 12., 4., 0.][(tick / 6) % 8];
                p.height = p.height.lerp(sample, 1. - (-26.0_f32 * dt).exp());
                let input = crate::game::Controls {
                    movement: if tick < 48 { Vec2::ZERO } else { Vec2::X },
                    ..Default::default()
                };
                motion.advance(&mut game.player, Map::Combat, input, tick as u32 + 1, dt);
                game.player.track_pointer(view.world_at(pointer), dt, 1.);
                let p = &game.player;
                let grip = view.screen_at(p.render_grip_origin());
                let arc = grip + view.screen_direction(p.aim) * grip.distance(pointer);
                if tick > 8 {
                    assert!(
                        (origin + arc * scale).distance(mouse) < 0.001,
                        "{size:?} tick {tick}"
                    );
                }
            }
        }
    }

    #[test]
    fn server_authoritative_prediction_tracks_real_fixed_step_under_stalls() {
        check_prediction_stalls(0.10);
        check_prediction_stalls(0.1001);
    }

    fn check_prediction_stalls(gap: f32) {
        use crate::carbine::Carbine;
        let w = WeaponKind::Carbine;
        let mut settings = GunSettings::defaults(Gun::Carbine);
        settings.set(Field::AutoEnabled, 1.);
        settings.set(Field::AutoInterval, gap);
        let mut gun = Carbine::new(settings, None, Some(30));
        gun.set_fire_mode(FireMode::Auto);
        let mut pred = FirePrediction::default();
        let mut shots = Vec::new();
        let mut feedback = Vec::new();
        let mut confirmed = 0;
        let mut ack = 0;
        let mut held = false;
        let mut frames = Vec::new();
        for tick in 0..80u32 {
            // Three ticks upstream. Miss a held sample and two render frames.
            if tick >= 3 && !matches!(tick - 3, 12 | 13 | 32) {
                ack = tick - 3 + 1;
                held = tick - 3 < 55;
            }
            gun.advance(1. / 60.);
            if held && gun.fire(Vec2::X).is_some() {
                shots.push(tick - 3);
            }
            frames.push((shots.len() as u32, ack, gun.rounds()));
            if matches!(tick, 12 | 13) { continue; }
            // 30 Hz snapshots, three ticks downstream and periodic loss.
            if tick >= 3 && tick % 2 == 1 && tick % 10 != 7 {
                let (count, seq, _) = frames[(tick - 3) as usize];
                for id in confirmed + 1..=count {
                    if !pred.confirm(id, w) { feedback.push(tick); }
                }
                confirmed = count;
                pred.reconcile(count, seq);
                pred.reconcile(count.saturating_sub(1), seq.saturating_sub(6));
            }
            if pred.trigger(tick + 1, tick as f32 / 60., w, FireMode::Auto, settings,
                            30 - confirmed as u16, tick < 55, tick == 0) {
                feedback.push(tick);
            }
        }
        println!("server={shots:?} feedback={feedback:?} rounds={}", gun.rounds());
        if gap == 0.10 {
            assert_eq!(shots, [0, 6, 12, 18, 24, 30, 36, 42, 48, 54]);
            assert_eq!(gun.rounds(), 20);
            assert_eq!(confirmed, 10);
            assert_eq!(feedback.len(), shots.len());
            assert!(pred.pending.is_empty());
            pred.interrupt();
            assert!(pred.trigger(81, 1.4, w, FireMode::Auto, settings, 20, true, true));
            assert!(pred.confirm(11, w));
            pred.reconcile(11, 81);
            assert!(pred.pending.is_empty());
            return;
        }
        assert_eq!(shots, [0, 7, 14, 21, 28, 35, 42, 49]);
        assert_eq!(gun.rounds(), 22);
        assert_eq!(feedback.first(), Some(&0));
        assert_eq!(feedback.len(), shots.len());
        assert!(pred.pending.is_empty());
        assert_eq!(confirmed, 8);
        pred.interrupt();
        assert!(pred.trigger(81, 1.4, w, FireMode::Auto, settings, 22, true, true));
        assert!(pred.confirm(9, w));
        pred.reconcile(9, 81);
        assert!(pred.pending.is_empty());
    }

    #[test]
    fn server_authoritative_prediction_bounds_stalls_and_retires_only_rejected_prefix() {
        let mut pred = FirePrediction::default();
        let mut settings = GunSettings::defaults(Gun::Carbine);
        settings.set(Field::AutoEnabled, 1.);
        // Preserve the original seven-tick loss/reordering fixture.
        settings.set(Field::AutoInterval, 0.1001);
        let w = WeaponKind::Carbine;
        let mut played = 0;
        for seq in 1..=60 {
            if pred.trigger(seq, seq as f32 / 60., w, FireMode::Auto, settings, 30, true, seq == 1) {
                played += 1;
            }
        }
        assert_eq!(played, 9);
        assert_eq!(pred.pending.len(), 9);
        pred.interrupt();
        assert!(pred.confirm(1, w));
        pred.reconcile(1, 5);
        assert_eq!(pred.pending.len(), 8);
        pred.reconcile(1, 60);
        assert!(pred.pending.is_empty());
        assert!(!pred.confirm(2, w));
        assert!(pred.trigger(61, 1.02, w, FireMode::Auto, settings, 29, true, true));
        assert!(pred.confirm(2, w));
        pred.reconcile(2, 61);
        assert!(pred.pending.is_empty());
        // A delayed acknowledgement for an interrupted press must not
        // discard a prediction made with the newly selected weapon.
        assert!(pred.trigger(75, 1.25, w, FireMode::Auto, settings, 28, true, true));
        pred.interrupt();
        let other = WeaponKind::Pistol;
        let mut pistol = GunSettings::defaults(Gun::Carbine);
        pistol.set(Field::SingleEnabled, 1.);
        assert!(pred.trigger(76, 1.27, other, FireMode::Single, pistol, 11, true, true));
        assert!(pred.confirm(3, other), "coalesced ack must not replay the new weapon");
        pred.reconcile(3, 76);
        assert!(pred.pending.is_empty());
    }

    #[test]
    fn server_authoritative_balance_room_prediction() {
        let mut package = crate::profile::Profile::legacy();
        package.combat.max_hp = 173.;
        let frost = WeaponKind::Frost.asset_index().unwrap();
        package.tuning.catalog[frost].set(Field::SingleInterval, 2.5);
        package.tuning.carbine.set(Field::AutoInterval, 0.37);
        let p = crate::profile::Profile::unpack(&package.compress(), package.crc()).unwrap();
        let _scope = crate::profile::enter(Some(std::sync::Arc::new(p)));
        let s = crate::bots::sdk::active_tuning_and_profiles().0.carbine;
        let mut pred = FirePrediction::default();
        let mut fire = |t: u32| {
            pred.trigger(
                t + 1,
                t as f32 / 60.,
                WeaponKind::Carbine,
                FireMode::Auto,
                s,
                30,
                true,
                t == 0,
            )
        };
        assert!(fire(0));
        for t in 1..23 {
            assert!(!fire(t));
        }
        assert!(fire(23));
        assert_eq!(crate::editor::combat::max_hp(), 173.);
        let settings = crate::bots::sdk::active_tuning_and_profiles().0.catalog[frost];
        for (tick, rounds, expected) in [(0, 4, true), (149, 3, false), (150, 3, true), (300, 0, false)] {
            assert_eq!(pred.trigger(tick + 1, tick as f32 / 60., WeaponKind::Frost,
                FireMode::Single, settings, rounds, true, true), expected);
        }
        drop(_scope);
        assert!(crate::profile::current(|_| ()).is_none());
    }

    #[test]
    fn server_authoritative_balance_prediction_boundaries() {
        for (gap, ticks) in [
            (0.1, 6),
            (0.45, 27),
            (1.8, 108),
            (1.9, 114),
            (0.08, 5),
            (0.18, 11),
            (0.1_f32.next_up(), 7),
            (0.1001, 7),
        ] {
            let mut pred = FirePrediction::default();
            let mut settings = GunSettings::factory(Gun::Carbine);
            settings.set(Field::AutoInterval, gap);
            let mut trigger = |t: u32| {
                pred.trigger(
                    t + 1,
                    t as f32 / 60.,
                    WeaponKind::Carbine,
                    FireMode::Auto,
                    settings,
                    30,
                    true,
                    t == 0,
                )
            };
            assert!(trigger(0));
            for t in 1..=ticks {
                assert_eq!(trigger(t), t == ticks, "gap={gap} tick={t}");
            }
            assert!(trigger(600));
            assert!(!trigger(600 + ticks - 1));
            assert!(trigger(600 + ticks));
            let delayed = 601 + 2 * ticks;
            assert!(trigger(delayed));
            assert!(!trigger(delayed + ticks - 1));
            assert!(trigger(delayed + ticks));
        }
    }

    #[test]
    fn server_authoritative_balance_burst_spacing() {
        let mut settings = GunSettings::factory(Gun::Carbine);
        settings.set(Field::BurstEnabled, 1.);
        settings.set(Field::BurstSpacing, 0.1);
        settings.set(Field::BurstInterval, 0.18);
        let mut rifle = crate::carbine::Carbine::new(settings, None, Some(30));
        rifle.set_fire_mode(FireMode::Burst);
        let mut pred = FirePrediction::default();
        let mut shots = Vec::new();
        for t in 0..40 {
            rifle.advance(1. / 60.);
            let pressed = matches!(t, 0 | 22 | 23);
            let feedback = pred.trigger(
                t + 1,
                t as f32 / 60.,
                WeaponKind::Carbine,
                FireMode::Burst,
                settings,
                rifle.rounds().into(),
                pressed,
                pressed,
            );
            let fired =
                rifle.fire_control.wants_shot(pressed, pressed) && rifle.fire(Vec2::X).is_some();
            assert_eq!(feedback, fired, "tick={t}");
            if fired {
                shots.push(t);
            }
        }
        assert_eq!(shots, [0, 6, 12, 23, 29, 35]);
    }

    #[test]
    fn server_authoritative_fire_prediction_100ms_loss_and_reordering() {
        let mut pred = FirePrediction::default();
        let mut settings = GunSettings::defaults(Gun::Carbine);
        settings.set(Field::AutoEnabled, 1.);
        settings.set(Field::AutoInterval, 0.1);
        let w = WeaponKind::Carbine;
        let mut predicted = Vec::new();
        let mut delivered = 0;
        for tick in 1..=60 {
            // Six ticks of snapshot delay, every fourth snapshot dropped.
            if tick > 6 && tick % 4 != 0 {
                let ack = tick - 6;
                let count = predicted.iter().filter(|&&t| t <= ack).count() as u32;
                for id in delivered + 1..=count {
                    assert!(pred.confirm(id, w), "would play a duplicate for shot {id}");
                }
                delivered = count;
                pred.reconcile(count, ack);
                pred.reconcile(count.saturating_sub(1), ack.saturating_sub(6));
                assert_eq!(pred.confirmed, count);
            }
            if pred.trigger(tick, tick as f32 / 60., w, FireMode::Auto, settings,
                            5 - delivered as u16, true, tick == 1) {
                predicted.push(tick);
            }
        }
        assert_eq!(predicted.len(), 5);
        assert_eq!(predicted, [1, 7, 13, 19, 25]);
        assert!(predicted.windows(2).all(|p| (6..=7).contains(&(p[1]-p[0]))));
        assert_eq!(delivered, 5);
        assert!(pred.pending.is_empty());
        assert!(pred.trigger(61, 1.1, w, FireMode::Auto, settings, 1, true, true));
        pred.interrupt();
        assert!(pred.confirm(6,w));
        pred.reconcile(5, 70); // server rejected the press
        assert!(!pred.confirm(6,w));
        assert!(!pred.trigger(71, 1.2, w, FireMode::Auto, settings, 1, false, false));
        settings.set(Field::BurstEnabled, 1.);
        assert!(pred.trigger(72, 1.3, w, FireMode::Burst, settings, 3, true, true));
        pred.interrupt();
        assert!(!pred.trigger(90, 1.6, w, FireMode::Burst, settings, 3, false, false));
    }
}

#[test]
fn navigation_lan_loopback_overlay() {
    use crate::net::lan::Lan;
    use std::time::{Duration, Instant};
    let port = std::net::UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut host = OnlineController::new(HeroSkin::Default);
    let mut guest = OnlineController::new(HeroSkin::Default);
    host.lan = Some(Lan::loopback(port));
    guest.lan = Some(Lan::loopback(port));
    host.client = Some(host.lan.as_mut().unwrap().host(1).unwrap());
    for join in [false, true] {
        let start = Instant::now();
        loop {
            host.poll_overlay();
            guest.poll_overlay();
            if join {
                if guest.client.as_ref().unwrap().lobby.is_some() {
                    break;
                }
            } else if !host.lan.as_ref().unwrap().busy()
                && !guest.lan.as_ref().unwrap().rooms.is_empty()
            {
                let lan = guest.lan.as_mut().unwrap();
                let entry = lan.rooms[0].clone();
                assert_eq!(
                    entry.code,
                    host.client.as_ref().unwrap().lobby.as_ref().unwrap().code
                );
                guest.client = Some(lan.join(&entry, 2).unwrap());
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    assert!(
        host.client
            .as_ref()
            .unwrap()
            .lobby
            .as_ref()
            .unwrap()
            .is_host
    );
    assert!(
        !guest
            .client
            .as_ref()
            .unwrap()
            .lobby
            .as_ref()
            .unwrap()
            .is_host
    );
    guest.leave_all();
    host.leave_all();
}

#[test]
fn training_match_armor_snapshot() {
    let mut setup = crate::editor::combat::facility::setup();
    setup.slots[2..].fill(Slot::empty(IVec2::ZERO));
    setup.rules = MatchRules::legacy(&setup.slots, setup.config);
    let p = crate::profile::Profile::factory();
    let mut game = Game::with_tuning(Map::Skirmish(setup), p.tuning, p.targets, p.weapons);
    assert!(game.drill().is_none());
    let check = |game: &Game, expected| {
        let f = game.battle.as_ref().unwrap().human().unwrap();
        assert_eq!(game.player.armor, expected);
        assert_eq!(
            snapshot_armor(&crate::authority::snapshot_fighter(0, f)),
            expected
        );
    };
    for level in ArmorLevel::ALL_VESTS {
        let mut vest = ArmorState::from_level(level);
        vest.durability_units /= 2;
        game.inv_equip_armor(vest);
        check(&game, vest);
    }
    assert!(game.inv_take_armor().is_some());
    check(&game, ArmorState::NONE);
    let f = game.battle.as_mut().unwrap().fighters[1].as_mut().unwrap();
    f.armor = ArmorState::from_level(ArmorLevel::Lv1);
    f.armor
        .absorb(1_000_000, crate::armor::DamageSource::Bullet);
    assert!(!snapshot_armor(&crate::authority::snapshot_fighter(1, f)).is_intact());
    f.hp = 0.;
    let dead = crate::authority::snapshot_fighter(1, f);
    assert_eq!(dead.hp, 0.);
    f.hp = max_hp();
    f.armor = ArmorState::from_level(ArmorLevel::Lv3);
    assert_eq!(
        snapshot_armor(&crate::authority::snapshot_fighter(1, f)),
        f.armor
    );
}

pub fn room_stage(lobby:&crate::net::protocol::LobbySnapshot,hero:&HeroArt,anim:&HeroAnimation,t:f32,ping:u32,count:usize,compact:bool,unready_flash:bool,lang:Language){
 use crate::menu::backdrop::*;
 let stage_mode = if lobby.config.is_training() {
     2
 } else if lobby.config.is_survival() {
     0
 } else {
     1
 };
 landscape(stage_mode,t);
 draw_rectangle(0.,0.,480.,32.,SURFACE_1);
 draw_rectangle(0.,31.,480.,1.,BORDER_SUBTLE);
 draw_flat_panel(Rect::new(336.,5.,134.,22.),SURFACE_0,BORDER_SUBTLE);
 let badge=format!("{}  ·  {} {}",lang.text("Host profile","房主配置"),lang.text("Guards","守卫"),count);
 label_shadow(&badge,341.,7.,(124./width(&badge,1.)).min(0.56),TEXT_SECONDARY);
 label_shadow(&format!("CRC {:08X}",lobby.profile_crc),341.,17.,0.48,TEXT_MUTED);
 draw_flat_panel(Rect::new(148.,5.,138.,22.),SURFACE_0,BORDER_SUBTLE);
 label_shadow(lang.text("Code","房间号"),154.,12.,0.56,TEXT_SECONDARY);
 label_shadow(&lobby.code,184.,9.,0.92,ACCENT_GOLD);
 let latency=if ping==0{"-- ms".to_owned()}else{format!("{ping} ms")};
 label_shadow(&latency,291.,12.,0.58,if ping==0{TEXT_MUTED}else{SEMANTIC_OK});
 let mut seats=lobby.slots.iter().filter(|s|!s.spectator).collect::<Vec<_>>();
 let team=seats.iter().find(|s|s.slot==lobby.your_slot).map(|s|s.team);
 seats.sort_by_key(|s|(s.slot!=lobby.your_slot,!s.is_host,!s.is_human,Some(s.team)!=team));
 // When player-list drawer is expanded (`x=315..470`), show 3 cleanly staggered heroes above `skin_bar` (y=234),
 // and draw nameplates in a second pass after hero sprites so no sprite ever covers a teammate's nameplate!
 let mut placed = Vec::with_capacity(4);
 for (i,s) in seats.iter().take(if compact { 3 } else { 4 }).enumerate().rev(){
 let (x,y,z)=if compact{[(228.,214.,1.78),(172.,202.,1.36),(284.,202.,1.36)][i]}
 else{[(246.,218.,2.0),(178.,206.,2.0),(312.,208.,2.0),(374.,212.,1.5)][i]};
 let bob = ((t * 2.4 + i as f32 * 1.37).sin() * 0.6).round();
 let h=y-z*32.-14.+bob;
 actor(hero,skin_from_u8(s.skin),anim,vec2(x,y+bob),z);
 placed.push((s,x,h));
 }
 for (s,x,h) in placed {
 let w=if compact{52.}else{67.};
 let warn_unready = unready_flash && s.is_human && !s.ready && !s.spectator;
 draw_flat_panel(
  Rect::new(x-w/2.,h,w,12.),
  if warn_unready{color_u8!(72,26,30,248)}else{SURFACE_1},
  if warn_unready{SEMANTIC_DANGER}else{BORDER_SUBTLE},
 );
 draw_rectangle(x-w/2.+1.,h+1.,2.,10.,team_color(s.team));
 if s.is_host{for dx in [-4.,0.,4.]{draw_triangle(vec2(x+dx-3.,h-2.),vec2(x+dx+3.,h-2.),vec2(x+dx,h-8.),ACCENT_GOLD);}draw_rectangle(x-6.,h-3.,12.,2.,ACCENT_GOLD);}
 if s.ready{draw_micro_icon(MicroIcon::Check,vec2(x+w/2.-6.,h+6.),SEMANTIC_OK);}
 let name=s.name.chars().take(9).collect::<String>();
 label_shadow(&name,x-w/2.+4.,h+2.,((w-14.)/width(&name,1.)).min(0.64),if warn_unready{SEMANTIC_DANGER}else if s.ready{ACCENT_GOLD}else{TEXT_PRIMARY});
 }
}

fn draw_profile_diff_card(remote: Option<&crate::profile::Profile>, guard_count: usize, lang: Language) {
 use crate::gun_settings::Field;
 let card = Rect::new(306., 34., 168., 92.);
 draw_flat_panel(card, with_alpha(SURFACE_1, 0.97), BORDER_ACTIVE);
 draw_rectangle(card.x + 1., card.y + 1., 2., card.h - 2., ACCENT_GOLD);
 label_shadow(
  lang.text("Host Config vs Default", "房主配置对比默认"),
  card.x + 8.,
  card.y + 6.,
  0.54,
  ACCENT_GOLD,
 );
 draw_accent_divider(card.x + 6., card.y + 17., card.w - 12., BORDER_SUBTLE);
 let base = crate::profile::Profile::legacy();
 let Some(host) = remote else {
  label(
   lang.text("Syncing host profile...", "正在同步房主配置…"),
   card.x + 8.,
   card.y + 26.,
   0.52,
   TEXT_SECONDARY,
  );
  return;
 };
 let sniper_idx = crate::weapon::FIREARMS.iter().position(|f| f.id == "sniper");
 let sniper_host = sniper_idx.map_or(0., |i| host.tuning.catalog[i][Field::Damage]);
 let sniper_base = sniper_idx.map_or(0., |i| base.tuning.catalog[i][Field::Damage]);
 let base_guards = crate::editor::combat::guards::total(&base.guards);
 let rows: [(&str, f32, f32); 6] = [
  (lang.text("HP", "生命"), host.combat.max_hp, base.combat.max_hp),
  (lang.text("Carbine", "步枪"), host.tuning.carbine[Field::Damage], base.tuning.carbine[Field::Damage]),
  (lang.text("Shotgun", "霰弹"), host.tuning.shotgun[Field::Damage], base.tuning.shotgun[Field::Damage]),
  (lang.text("Sniper", "狙击"), sniper_host, sniper_base),
  (lang.text("Frag", "手雷"), host.combat.frag_max_damage, base.combat.frag_max_damage),
  (lang.text("Guards", "守卫"), guard_count as f32, base_guards as f32),
 ];
 for (i, (name, hv, bv)) in rows.iter().enumerate() {
  let y = card.y + 21. + i as f32 * 11.;
  label(name, card.x + 8., y, 0.50, TEXT_SECONDARY);
  let val_str = format!("{hv:.0}");
  let col = if (*hv - *bv).abs() < 0.05 {
   TEXT_SECONDARY
  } else if *hv > *bv {
   SEMANTIC_OK
  } else {
   SEMANTIC_DANGER
  };
  let tag = if (*hv - *bv).abs() < 0.05 {
   String::new()
  } else if *hv > *bv {
   format!(" (+{:.0})", hv - bv)
  } else {
   format!(" ({:.0})", hv - bv)
  };
  let full = format!("{val_str}{tag}");
  label(&full, card.right() - 8. - width(&full, 0.50), y, 0.50, col);
 }
}

#[cfg(feature="review")]
pub fn review(name:&str,p:&crate::profile::Profile,hero:&HeroArt,audio:&mut GameAudio,t:f32,lang:Language){
 use crate::net::protocol::{LobbySnapshot,LobbySlotInfo};
 let mut o=OnlineController::new(HeroSkin::Default);
 o.server_addr_text="127.0.0.1:45719".into();o.nickname_text="River".into();
 let mut c=NetClient::connect(&o.server_addr_text).unwrap();
 if name.starts_with("lan"){
    o.lan=Some(crate::net::lan::Lan::new());
    let fixture=match name{"lan-empty"=>None,"lan-full"=>Some(16),_=>Some(4)};
    o.lan_view(Vec2::ZERO,t,audio,lang,fixture);return;
 }
 if name.starts_with("browser"){
    c.review_directory();
    if name=="browser-empty"{c.rooms.clear();}
    if name=="browser-full"{c.rooms[0].players=16;c.rooms[0].state=crate::net::directory::State::Full;}
    o.client=Some(c);o.draw_browser(Vec2::ZERO,t,lang,hero,audio);return;
 }
 let n=if matches!(name,"drawer"|"drawer-end"|"rules"){16}else{4};
 c.lobby=Some(LobbySnapshot{profile_name:"Valley".into(),profile_crc:p.crc(),custom_map:Some(if name.starts_with("frost"){crate::editor::ruins::Ruin::Frost.packet()}else if name.starts_with("islands"){crate::editor::ruins::Ruin::Archipelago.packet()}else{crate::editor::ruins::Ruin::Delta.packet()}),code:"GBVH".into(),your_slot:0,is_host:true,in_match:false,config:RoomConfig{survival:true,..Default::default()},slots:(0..n).map(|i|LobbySlotInfo{spectator:false,slot:i,is_human:true,is_host:i==0,name:format!("River{:02}",i+1),skin:i%5,team:i%4,bot_preset:0,ping_ms:1,ready:i%3!=2}).collect()});
 o.client=Some(c);o.drawer=name.ends_with("rules");o.seats_open=name.starts_with("drawer");if name=="drawer-end"{o.seat_scroll=6;}o.preview_anim.advance(t,false,false,false);
 o.draw_room_lobby(Vec2::ZERO,t,lang,hero,audio);
}

#[cfg(feature="review")]
mod room_review;
#[cfg(feature="review")]
pub use room_review::exercise_room;
