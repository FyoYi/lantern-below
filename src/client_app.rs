use crate::{
    audio, balance, bots, capture, carbine, editor, gear_art, grenade, hero, inventory_ui, menu,
    pixel_text, view, weapon_art,
};
use crate::arena::{CameraShake, HEIGHT, Map, MapView, WIDTH};
use crate::audio::UiSfx;
use crate::game::{AimTarget, Controls, Game, Phase, SoundCue};
use crate::gun_menu::{Event, Menu};
use crate::gun_settings::{Field, Tuning};
use crate::localization::Language;
use macroquad::prelude::*;
use crate::menu::{
    FrameMenuContext, MenuCommand, MenuPage, MenuSystem, PauseContext,
    config::{AppSettings, BindAction, CareerStats, KeyBindings, ScaleMode},
};
use crate::training::TargetSettings;
use crate::weapon::WeaponKind;
use crate::weapon_settings::{Module, WeaponProfiles};

#[derive(Clone, Copy, PartialEq, Eq)]
enum AppScreen {
    MainMenu,
    Editor,
    Playing,
    Online,
}

// Rules temporarily reuses the editor. Keep its outer return path untouched.
struct RulesReturn {
    origin: AppScreen,
    pages: menu::MenuStack,
    draft: Menu,
}

impl RulesReturn {
    fn restore(mut self, stack: &mut menu::MenuStack, menu: &mut Menu) -> (AppScreen, bool) {
        *stack = self.pages;
        self.draft.resume_draft();
        *menu = self.draft;
        (self.origin, self.origin == AppScreen::Editor)
    }
}

async fn startup_frame(label: &str, progress: f32) {
    pixel_text::set_raster_scale_f32(screen_dpi_scale().max(1.0));
    clear_background(menu::widgets::SURFACE_0);
    let scale = (screen_width() / WIDTH).min(screen_height() / HEIGHT);
    let px = screen_width() * 0.5 - 98. * scale;
    let py = screen_height() * 0.5 - 26. * scale;
    menu::widgets::draw_flat_panel(
        Rect::new(px, py, 196. * scale, 52. * scale),
        menu::widgets::SURFACE_1,
        menu::widgets::BORDER_SUBTLE,
    );
    let x = screen_width() * 0.5 - 86. * scale;
    let y = screen_height() * 0.5;
    pixel_text::label_shadow(label, x, y - 16. * scale, scale * 0.85, menu::widgets::ACCENT_GOLD);
    draw_rectangle(
        x,
        y + 9. * scale,
        172. * scale,
        3. * scale,
        menu::widgets::SURFACE_0,
    );
    draw_rectangle(
        x,
        y + 9. * scale,
        172. * scale * progress,
        3. * scale,
        menu::widgets::ACCENT_GOLD,
    );
    next_frame().await;
}

pub fn client_window() -> Conf {
    Conf {
        window_title: "灯下遗迹 · Lantern Below".to_owned(),
        window_width: (WIDTH * 2.0) as i32,
        window_height: (HEIGHT * 2.0) as i32,
        window_resizable: true,
        high_dpi: true,
        sample_count: 1,
        ..Default::default()
    }
}

struct PlaySession {
    game: Game,
    camera: MapView,
    camera_shake: CameraShake,
    match_recorded: bool,
    mouse_aim: bool,
    last_pointer_target: Option<Vec2>,
    last_air_aim: Option<Vec2>,
    prev_airlift_phase: Option<crate::editor::combat::survival::airlift::Phase>,
    atk_was_down: bool,
    atlas:view::atlas::MapInput,
    ui_holds_trigger: bool,
    map_used: bool,
    inventory_ui: inventory_ui::InventoryUi,
    ping_wheel: view::PingWheelUi,
    spectator_free_cam: bool,
    spectator_pos: Vec2,
    spectator_zoom: f32,
    spectator_target_zoom: f32,
    minimap_cache: view::MinimapCache,
    result_ui: view::ResultScreenState,
}

impl PlaySession {
    fn launch(
        map: Map,
        tuning: Tuning,
        targets: TargetSettings,
        profiles: &WeaponProfiles,
        keybinds: &KeyBindings,
    ) -> Box<Self> {
        let mut game = Game::with_tuning(map, tuning, targets, profiles.clone());
        if let Some(b)=game.battle.as_mut() {
            b.begin_airlift();
            if b.local_in_air() && let Some(f)=b.human() {
                game.player.pos=f.pos;
                game.player.loadout=f.loadout;
            }
        }
        let camera = MapView::follow(game.map, game.camera_subject());
        let atk_was_down = keybinds.is_down(BindAction::Attack);
        let ui_holds_trigger = is_mouse_button_down(MouseButton::Left);
        let spectator_pos = game.camera_subject();
        let spectator_free_cam = matches!(map, Map::Skirmish(s) if s.human().is_none());
        Box::new(Self {
            game,
            camera,
            camera_shake: CameraShake::default(),
            match_recorded: false,
            mouse_aim: false,
            last_pointer_target: None,
            last_air_aim: None,
            prev_airlift_phase: None,
            atk_was_down,
            ui_holds_trigger,
            atlas:Default::default(),
            map_used: false,
            inventory_ui: inventory_ui::InventoryUi::default(),
            ping_wheel: view::PingWheelUi::default(),
            spectator_free_cam,
            spectator_pos,
            spectator_zoom: 1.0,
            spectator_target_zoom: 1.0,
            minimap_cache: view::MinimapCache::new(),
            result_ui: view::ResultScreenState::default(),
        })
    }
}

fn apply_settings_change(
    settings: &AppSettings,
    resolution_changed: bool,
    fullscreen_changed: bool,
    game_audio: &mut audio::GameAudio,
    gun_menu: &mut Menu,
    windowed_size: &mut Option<(f32, f32)>,
    #[cfg(target_os = "windows")] windowed_position: &mut (u32, u32),
) {
    game_audio.apply_settings(settings.master_volume, settings.sfx_volume, settings.muted);
    gun_menu.set_language(settings.language);
    if fullscreen_changed {
        set_fullscreen_state(
            settings.fullscreen,
            settings.resolution.dimensions(),
            windowed_size,
            #[cfg(target_os = "windows")]
            windowed_position,
        );
    } else if resolution_changed && !settings.fullscreen {
        let (w, h) = settings.resolution.dimensions();
        request_new_screen_size(w, h);
    }
    let _ = settings.save();
}

fn record_visit(map: Map, stats: &mut CareerStats) -> bool {
    if map != Map::Training { return false; }
    stats.training_visits += 1;
    true
}

fn record_peak(game: &Game, stats: &mut CareerStats) -> bool {
    let Some(d) = game.drill() else {return false};
    let dps = d.meter.dps(game.time, 1.);
    if dps <= stats.best_training_dps {return false;}
    stats.best_training_dps = dps;
    true
}

fn apply_skin(game: &mut Game, skin: hero::HeroSkin) {
    game.player_skin = skin;
    if let Some(battle) = game.battle.as_deref_mut() {
        battle.human_skin = skin;
    }
}

fn equip_codex_weapon_for_training(
    game: &mut Game,
    kind: WeaponKind,
    kit: crate::attachments::WeaponAttachments,
    profiles: &WeaponProfiles,
) {
    game.teleport(1);
    let slot_idx = if crate::grenade::is_sidearm_weapon(kind) {
        crate::grenade::SLOT_SIDEARM
    } else {
        crate::grenade::SLOT_PRIMARY_1
    };
    let mut clean_kit = crate::attachments::WeaponAttachments::new();
    for slot in crate::attachments::AttachmentSlot::ALL {
        if let Some(att) = kit.get(slot) {
            if profiles.allows(kind, att) {
                let _ = clean_kit.install(att, profiles.attachment_slots(kind));
            }
        }
    }
    game.player.loadout.slots[slot_idx] = Some(crate::grenade::SlotEntry::weapon_with(
        kind,
        None,
        clean_kit,
    ));
    game.player.loadout.active = slot_idx;
    game.player.loadout.thrown = false;
    game.player.equip_fresh(kind);
    if let Some(caliber) = crate::ammo::AmmoCaliber::for_weapon(kind) {
        match kind {
            WeaponKind::Shotgun => {
                let cap = game.player.shotgun.settings.capacity();
                game.player.shotgun.rounds = cap;
            }
            WeaponKind::Crossbow => {
                let cap = game.player.crossbow.settings.capacity();
                game.player.crossbow.rounds = cap;
            }
            _ => {
                let cap = game.player.carbine.settings.capacity();
                game.player
                    .carbine
                    .set_rounds(cap);
            }
        }
        game.player.save_active_ammo();
        for _ in 0..16 {
            if game
                .player
                .inventory
                .add_item(crate::inventory::InvItemKind::Ammo {
                    caliber,
                    count: caliber.max_stack(),
                })
                .is_some()
            {
                break;
            }
        }
        game.player.sync_inventory_reserve();
    }
}

fn skin_click(skin: hero::HeroSkin, pointer: Vec2) -> Option<hero::HeroSkin> {
    let (_,prev,next) = view::training_skin_picker_rects();
    if prev.contains(pointer) {Some(skin.prev())}
    else if next.contains(pointer) {Some(skin.next())}
    else {None}
}

#[allow(clippy::too_many_arguments)]
fn enter_playing(
    map: Map,
    tuning: Tuning,
    targets: TargetSettings,
    profiles: &WeaponProfiles,
    keybinds: &KeyBindings,
    session: &mut Box<PlaySession>,
    screen: &mut AppScreen,
    menu_sys: &mut MenuSystem,
    stats: &mut CareerStats,
) {
    if record_visit(map, stats) {
        let _ = stats.save();
    }
    *session = PlaySession::launch(map, tuning, targets, profiles, keybinds);
    *screen = AppScreen::Playing;
    menu_sys.stack.clear();
}

fn set_fullscreen_state(
    fullscreen: bool,
    resolution: (f32, f32),
    windowed_size: &mut Option<(f32, f32)>,
    #[cfg(target_os = "windows")] windowed_position: &mut (u32, u32),
) {
    if fullscreen {
        if windowed_size.is_none() {
            *windowed_size = Some((screen_width(), screen_height()));
            #[cfg(target_os = "windows")]
            {
                *windowed_position = macroquad::miniquad::window::get_window_position();
            }
        }
        set_fullscreen(true);
    } else {
        set_fullscreen(false);
        let (w, h) = windowed_size.take().unwrap_or(resolution);
        request_new_screen_size(w, h);
        #[cfg(target_os = "windows")]
        macroquad::miniquad::window::set_window_position(
            windowed_position.0,
            windowed_position.1,
        );
    }
}

pub async fn run_client() {
    let tick = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    rand::srand((tick ^ (tick >> 64)) as u64);
    #[cfg(target_os = "windows")]
    macroquad::miniquad::window::set_ime_enabled(false);

    // Single-file builds also carry the recording credits alongside the local settings.
    let folder=crate::localization::settings_dir();
    let credits=folder.join("Valley-v22-audio-credits.txt");
    if !credits.exists() && std::fs::create_dir_all(&folder).is_ok() {
        let _=std::fs::write(credits,include_bytes!("../assets/valley22/CREDITS.txt"));
    }
    let mut settings = AppSettings::load();
    let mut stats = CareerStats::load();
    let mut stats_dirty = false;

    startup_frame(settings.language.text("Loading heroes & gear...", "正在加载角色与装备…"), 0.15).await;
    let hero = hero::HeroArt::load();
    let weapons = weapon_art::WeaponSprites::load();
    let gear = gear_art::GearSprites::load();
    let mut fog_renderer = view::FogRenderer::new();
    startup_frame(settings.language.text("Loading audio...", "正在加载声音…"), 0.55).await;
    let mut game_audio = audio::GameAudio::load().await;
    game_audio.apply_settings(settings.master_volume, settings.sfx_volume, settings.muted);

    let mut capture = capture::Capture::default();
    let mut canvas_size = (0u32, 0u32);
    let mut canvas_filter = settings.scale_mode;
    let mut canvas_camera = Camera2D::from_display_rect(Rect::new(0.0, 0.0, WIDTH, HEIGHT));
    let base_zoom = canvas_camera.zoom;
    let canvas_center = canvas_camera.target;

    startup_frame(settings.language.text("Preparing profiles & maps...", "正在准备方案与地图…"), 0.8).await;
    let mut hub = crate::hub::Hub::new();
    let startup = hub.store.startup();
    balance::set_combat_balance(startup.combat);
    crate::profile::set_local(startup.guards);
    let mut tuning = startup.tuning;
    let mut targets = startup.targets;
    startup.attachments.activate();
    let mut profiles = startup.weapons;
    let mut discovery = None;
    let mut return_to_codex_from_training = false;
    let mut editor_return = None;
    let mut rules_return = None;
    let mut training_from_editor = false;
    let mut overlay = false;
    bots::sdk::sync_weapon_specs(&tuning, &profiles);

    let mut gun_menu = Menu::new(tuning, settings.language);
    let mut menu_sys = MenuSystem::new();
    let mut editor = editor::Editor::new();
    let mut screen = AppScreen::MainMenu;
    let mut selected_player_skin = hero::HeroSkin::ALL
        .get(usize::from(settings.hero_skin))
        .copied()
        .unwrap_or(hero::HeroSkin::Default);
    let mut online = crate::online::OnlineController::new(selected_player_skin);
    online.apply_persisted_identity(
        settings.nickname.as_str(),
        selected_player_skin,
        settings.last_server_addr.as_str(),
    );
    menu_sys.skin = selected_player_skin;
    menu_sys.nick = if settings.nickname.is_empty() {
        online.nickname_text.clone()
    } else {
        settings.nickname.as_str().to_owned()
    };
    menu::widgets::sync_seen_tips_mask(settings.seen_tips);
    let mut last_saved_skin = settings.hero_skin;
    let mut last_saved_nick = settings.nickname.as_str().to_owned();
    let mut last_saved_server = settings.last_server_addr.as_str().to_owned();

    let mut session = PlaySession::launch(
        Map::Training,
        tuning,
        targets,
        &profiles,
        &settings.keybinds,
    );
    session.game.player_skin = selected_player_skin;

    let mut last_mouse = Vec2::from(mouse_position());
    let mut windowed_size: Option<(f32, f32)> = None;
    #[cfg(target_os = "windows")]
    let mut windowed_position = (0u32, 0u32);
    #[cfg(target_os = "windows")]
    let mut name_ime = false;

    if settings.fullscreen {
        let res = settings.resolution.dimensions();
        windowed_size = Some(res);
        set_fullscreen_state(
            true,
            res,
            &mut windowed_size,
            #[cfg(target_os = "windows")]
            &mut windowed_position,
        );
    } else if settings.resolution != menu::config::ResolutionPreset::R960x540 {
        let (w, h) = settings.resolution.dimensions();
        request_new_screen_size(w, h);
    }

    crate::update::ready();
    loop {
        let now_clock = get_time() as f32;
        if is_key_pressed(KeyCode::F11) {
            settings.fullscreen = !settings.fullscreen;
            set_fullscreen_state(
                settings.fullscreen,
                settings.resolution.dimensions(),
                &mut windowed_size,
                #[cfg(target_os = "windows")]
                &mut windowed_position,
            );
            let _ = settings.save();
        }
        let dt = get_frame_time().min(0.125);
        let dpi = screen_dpi_scale().max(1.0);
        let (origin, scale) = viewport(settings.scale_mode, dpi);
        let phys_w = (WIDTH * scale * dpi).round().clamp(WIDTH, 7680.0) as u32;
        let phys_h = (HEIGHT * scale * dpi).round().clamp(HEIGHT, 4320.0) as u32;
        let phys_scale = (scale * dpi).clamp(1.0, 16.0);
        if (phys_w, phys_h) != canvas_size || canvas_filter != settings.scale_mode {
            let canvas = render_target(phys_w, phys_h);
            canvas.texture.set_filter(if settings.scale_mode == ScaleMode::FitLinear {
                FilterMode::Linear
            } else {
                FilterMode::Nearest
            });
            canvas_camera.render_target = Some(canvas);
            canvas_size = (phys_w, phys_h);
            canvas_filter = settings.scale_mode;
        }
        pixel_text::set_raster_scale_f32(phys_scale);
        let mouse = Vec2::from(mouse_position());
        let pointer = (mouse - origin) / scale;

        macro_rules! loading {
            ($en:expr, $zh:expr) => {{
                let msg = settings.language.text($en, $zh);
                canvas_camera.zoom = base_zoom;
                canvas_camera.rotation = 0.;
                canvas_camera.target = canvas_center;
                for step in 0..2 {
                    set_camera(&canvas_camera);
                    clear_background(menu::widgets::SURFACE_0);
                    menu::widgets::draw_flat_panel(
                        Rect::new(142., 106., 196., 54.),
                        menu::widgets::SURFACE_1,
                        menu::widgets::BORDER_SUBTLE,
                    );
                    pixel_text::label_bold_shadow(msg, 154., 118., 0.82, menu::widgets::ACCENT_GOLD);
                    draw_rectangle(154., 143., 172., 3., menu::widgets::SURFACE_0);
                    draw_rectangle(154., 143., 72. + step as f32 * 88., 3., menu::widgets::ACCENT_GOLD);
                    present(
                        &canvas_camera,
                        origin,
                        scale,
                        &mut capture,
                        settings.language,
                    );
                    next_frame().await;
                }
            }};
        }
        // Reset HUD overlay state on non-match screens; Playing / Online match sets live state right before draw_match.
        crate::menu::widgets::set_hud_overlay_state(false, false);

        // Poll contextual tip mask, online match stats, open-character signal & debounced identity persistence.
        if let Some(mask) = menu::widgets::take_dirty_tips_mask()
            && settings.seen_tips != mask
        {
            settings.seen_tips = mask;
            let _ = settings.save();
        }
        if let Some(rec) = online.take_match_record() {
            stats.matches_played += 1;
            stats.skirmish_played += 1;
            if rec.won {
                stats.wins += 1;
            }
            stats.total_kills += rec.kills;
            stats.total_deaths += rec.deaths;
            stats.best_match_damage = stats.best_match_damage.max(rec.damage);
            let _ = stats.save();
        }
        if online.take_open_character() {
            online.leave_all();
            selected_player_skin = online.selected_skin;
            session.game.player_skin = selected_player_skin;
            menu_sys.skin = selected_player_skin;
            screen = AppScreen::MainMenu;
            menu_sys.stack.replace(MenuPage::MainMenu);
            menu_sys.stack.navigate(MenuPage::Character);
        }
        {
            let cur_skin_u8 = hero::HeroSkin::ALL
                .iter()
                .position(|&s| s == selected_player_skin)
                .unwrap_or(0) as u8;
            let cur_nick = online.nickname_text.as_str();
            let cur_srv = online.server_addr_text.as_str();
            if cur_skin_u8 != last_saved_skin
                || (!menu_sys.naming && cur_nick != last_saved_nick)
                || cur_srv != last_saved_server
            {
                let mut dirty = false;
                if cur_skin_u8 != last_saved_skin {
                    settings.hero_skin = cur_skin_u8;
                    last_saved_skin = cur_skin_u8;
                    dirty = true;
                }
                if !menu_sys.naming && cur_nick != last_saved_nick {
                    settings.nickname.set(cur_nick);
                    last_saved_nick = settings.nickname.as_str().to_owned();
                    dirty = true;
                }
                if cur_srv != last_saved_server {
                    settings.last_server_addr.set(cur_srv);
                    last_saved_server = settings.last_server_addr.as_str().to_owned();
                    dirty = true;
                }
                if dirty {
                    let _ = settings.save();
                }
            }
        }
        if screen==AppScreen::MainMenu && menu_sys.stack.top()==Some(MenuPage::Workshop)&&!menu_sys.stack.has_confirm()&&!hub.open {hub.open=true;}
        if hub.open
            || (screen == AppScreen::MainMenu
                && !gun_menu.open()
                && menu_sys.stack.top() == Some(MenuPage::MainMenu)
                && !menu_sys.stack.has_confirm())
        {
            let current = crate::profile::Profile {
                attachments: crate::attachments::AttachmentProfiles::local(),
                guards: crate::profile::local(),
                combat: balance::combat_balance(),
                tuning,
                targets,
                weapons: profiles.clone(),
            };
            hub.language=settings.language;
            hub.poll(&current);
            if hub.blocking() {
                set_camera(&canvas_camera);
                clear_background(menu::widgets::SURFACE_0);
                let lobby=screen==AppScreen::MainMenu&&menu_sys.stack.top()==Some(MenuPage::Workshop);
                let change=if lobby{hub.draw_lobby(pointer,&current,&mut menu_sys,settings.language)}else{hub.draw(pointer,&current)};
                if hub.take_open_dev() {
                    loading!("Opening Developer Mode...", "正在准备开发者模式…");
                    gun_menu.open_developer(tuning, &profiles, targets);
                }
                if let Some(p) = change {
                    session
                        .game
                        .rescale_vitals(&balance::combat_balance(), &p.combat);
                    session.game.exercise_settings(p.targets);
                    tuning = p.tuning;
                    crate::profile::set_local(p.guards); targets = p.targets;
                    p.attachments.activate();
                    profiles = p.weapons;
                    menu_sys.codex.revalidate(&profiles);
                    balance::set_combat_balance(p.combat);
                    bots::sdk::sync_weapon_specs(&tuning, &profiles);
                    session.game.apply_tuning(tuning);
                    session.game.apply_profiles(profiles.clone());
                }
                #[cfg(target_os = "windows")]
                if name_ime != hub.editing_name() {
                    name_ime = hub.editing_name();
                    macroquad::miniquad::window::set_ime_enabled(name_ime);
                }
                present(
                    &canvas_camera,
                    origin,
                    scale,
                    &mut capture,
                    settings.language,
                );
                next_frame().await;
                continue;
            }
        }
        // Global UI overlay (Developer weapon settings / Target console).
        menu_sys.settings_state.online = screen == AppScreen::Online;
        gun_menu.allow_rules = rules_return.is_none()
            && (screen == AppScreen::MainMenu || (screen == AppScreen::Editor && overlay));
        let dev_open_before = gun_menu.open();
        let dev_event = if screen == AppScreen::Online {
            Event::None
        } else {
            gun_menu.update(pointer, tuning, targets, &profiles)
        };
        if gun_menu.parts_dirty {
            let disk = gun_menu.publish_parts();
            session.game.player.refresh_kit();
            session.game.player.save_active_ammo();
            if !matches!(dev_event, Event::Apply(..)) {
                let saved = hub.store.active().is_some_and(|n| {
                    hub.store
                        .save(
                            &n,
                            &crate::profile::Profile {
                                attachments: crate::attachments::AttachmentProfiles::local(),
                                guards: crate::profile::local(),
                                combat: balance::combat_balance(),
                                tuning,
                                targets,
                                weapons: profiles.clone(),
                            },
                            false,
                        )
                        .is_ok()
                });
                if !disk || !saved {
                    gun_menu.report_saved(false);
                }
            }
        }
        match dev_event {
            Event::Apply(values, weapon_profiles, balance, target_values) => {
                let old = balance::combat_balance();
                session.game.rescale_vitals(&old, &balance);
                balance::set_combat_balance(balance);
                let targets_changed = targets != target_values;
                if targets_changed {
                    targets = target_values;
                    session.game.exercise_settings(targets);
                }
                tuning = values;
                profiles = weapon_profiles;
                menu_sys.codex.revalidate(&profiles);
                bots::sdk::sync_weapon_specs(&tuning, &profiles);
                session.game.apply_tuning(tuning);
                session.game.apply_profiles(profiles.clone());
                let saved = hub.store.active().is_some_and(|n| {
                    hub.store
                        .save(
                            &n,
                            &crate::profile::Profile {
                                attachments: crate::attachments::AttachmentProfiles::local(),
                                guards: crate::profile::local(),
                                combat: balance,
                                tuning,
                                targets,
                                weapons: profiles.clone(),
                            },
                            false,
                        )
                        .is_ok()
                });
                gun_menu.report_saved(saved);
                game_audio.play_ui_sfx(UiSfx::Confirm, now_clock);
            }
            Event::CloseGuards=>gun_menu.guards=None,
            Event::Guards(guards)=>{
                let p=crate::profile::Profile { attachments:crate::attachments::AttachmentProfiles::local(),guards,combat:balance::combat_balance(),tuning,targets,weapons:profiles.clone()};
                let ok=hub.store.active().is_some_and(|name|hub.store.save(&name,&p,false).is_ok());
                if ok{if let Some(d)=&mut gun_menu.guards{d.crc=p.crc();}crate::profile::set_local(p.guards);}
                if let Some(d)=&mut gun_menu.guards{d.notice=if ok{"已保存生效"}else{"保存失败，请检查当前方案"};}
            }
            Event::ApplyTargets(values) => {
                targets = values;
                session.game.exercise_settings(targets);
                gun_menu.report_saved(hub.store.active().is_some_and(|n| {
                    hub.store
                        .save(
                            &n,
                            &crate::profile::Profile {
                                attachments: crate::attachments::AttachmentProfiles::local(),
                                guards: crate::profile::local(),
                                combat: balance::combat_balance(),
                                tuning,
                                targets,
                                weapons: profiles.clone(),
                            },
                            false,
                        )
                        .is_ok()
                }));
                game_audio.play_ui_sfx(UiSfx::Confirm, now_clock);
            }
            Event::Rules => {
                rules_return = Some(RulesReturn {
                    origin: screen,
                    pages: std::mem::take(&mut menu_sys.stack),
                    draft: std::mem::replace(&mut gun_menu, Menu::new(tuning, settings.language)),
                });
                overlay = false;
                loading!("Opening Match Rules...", "正在打开对局规则…");
                screen = AppScreen::Editor;
                menu_sys.stack.clear();
            }
            Event::SetVolume(level) => {
                settings.master_volume = level.min(100);
                game_audio.apply_settings(settings.master_volume, settings.sfx_volume, settings.muted);
                let _ = settings.save();
                game_audio.play_ui_sfx(UiSfx::Click, now_clock);
            }
            Event::Changed => game_audio.play_ui_sfx(UiSfx::Click, now_clock),
            Event::Restart | Event::Home | Event::None => {}
        }
        let dev_blocking = dev_open_before || gun_menu.open();

        #[cfg(target_os = "windows")]
        {
            let want_ime = gun_menu.editing_name()
                || menu_sys.editing_text()
                || (screen == AppScreen::Online && online.editing_text());
            if name_ime != want_ime {
                name_ime = want_ime;
                macroquad::miniquad::window::set_ime_enabled(name_ime);
            }
        }

        let shortcut = Rect::new(428., 0., 51., 11.);
        let editor_shortcut_hit = screen == AppScreen::Editor
            && shortcut.contains(pointer)
            && is_mouse_button_pressed(MouseButton::Left);
        if matches!(screen, AppScreen::Editor | AppScreen::Online)
            && !dev_blocking
            && !menu_sys.is_open()
            && (screen == AppScreen::Editor || (online.in_lobby() && !online.editing_text()))
            && (is_key_pressed(KeyCode::F2) || editor_shortcut_hit)
        {
            overlay = true;
            menu_sys.stack.push(MenuPage::Settings);
        }
        if overlay && !dev_blocking {
            if screen == AppScreen::Online {
                online.poll_overlay();
            }
            set_camera(&canvas_camera);
            clear_background(menu::widgets::SURFACE_0);
            let (cmd, _) = menu_sys.draw_and_update(
                FrameMenuContext {
                    dt,
                    pointer,
                    esc_allowed: true,
                    weapons: &weapons,
                    gear: &gear,
                    tuning: &tuning,
                    profiles: &profiles,
                    stats,
                },
                &mut settings,
            );
            match cmd {
                MenuCommand::Hub => hub.show(),
                MenuCommand::OpenDevWeapons if screen != AppScreen::Online => {
                    loading!("Opening Developer Mode...", "正在准备开发者模式…");
                    gun_menu.open_developer(tuning, &profiles, targets);
                }
                MenuCommand::SettingsChanged {
                    resolution_changed,
                    fullscreen_changed,
                } => apply_settings_change(
                    &settings,
                    resolution_changed,
                    fullscreen_changed,
                    &mut game_audio,
                    &mut gun_menu,
                    &mut windowed_size,
                    #[cfg(target_os = "windows")]
                    &mut windowed_position,
                ),
                _ => {}
            }
            overlay = menu_sys.is_open();
            present(
                &canvas_camera,
                origin,
                scale,
                &mut capture,
                settings.language,
            );
            next_frame().await;
            continue;
        }
        if screen == AppScreen::Online {
            let mut outcome = online.update_and_draw(
                pointer,
                dt,
                now_clock,
                &settings,
                &hero,
                &weapons,
                &gear,
                tuning,
                targets,
                &profiles,
                &mut fog_renderer,
                &mut game_audio,
                &mut canvas_camera,
                base_zoom,
                canvas_center,
            );
            if selected_player_skin != online.selected_skin {
                selected_player_skin = online.selected_skin;
                session.game.player_skin = selected_player_skin;
            }
            canvas_camera.zoom = base_zoom;
            canvas_camera.target = canvas_center;
            canvas_camera.rotation = 0.;
            set_camera(&canvas_camera);
            if gun_menu.open() {
                gun_menu.draw(pointer, &gear, &weapons, false, game_audio.volume);
            }
            if online.paused() {
                let just_opened_pause = !menu_sys.is_open();
                if just_opened_pause {
                    menu_sys.stack.replace(MenuPage::Pause(PauseContext {
                        is_skirmish: false,
                        online: true,
                    }));
                }
                let (cmd, sfx_list) = menu_sys.draw_and_update(
                    FrameMenuContext {
                        dt,
                        pointer,
                        esc_allowed: !just_opened_pause,
                        weapons: &weapons,
                        gear: &gear,
                        tuning: &tuning,
                        profiles: &profiles,
                        stats,
                    },
                    &mut settings,
                );
                if matches!(menu_sys.stack.top(), Some(MenuPage::Pause(_)))
                    && !menu_sys.stack.has_confirm()
                {
                    online.draw_host_return_overlay(
                        pointer,
                        now_clock,
                        settings.language,
                        &mut game_audio,
                    );
                }
                for sfx in sfx_list {
                    game_audio.play_ui_sfx(sfx, now_clock);
                }
                match cmd {
                    MenuCommand::Resume => {
                        menu_sys.stack.clear();
                        online.resume();
                    }
                    MenuCommand::ReturnToMainMenu => {
                        outcome = crate::online::OnlineOutcome::ExitToMainMenu;
                    }
                    MenuCommand::SettingsChanged {
                        resolution_changed,
                        fullscreen_changed,
                    } => {
                        apply_settings_change(
                            &settings,
                            resolution_changed,
                            fullscreen_changed,
                            &mut game_audio,
                            &mut gun_menu,
                            &mut windowed_size,
                            #[cfg(target_os = "windows")]
                            &mut windowed_position,
                        );
                    }
                    _ => {}
                }
            } else if menu_sys.is_open() {
                menu_sys.stack.clear();
            }
            if matches!(outcome, crate::online::OnlineOutcome::ExitToMainMenu) {
                online.leave_all();
                selected_player_skin = online.selected_skin;
                session.game.player_skin = selected_player_skin;
                menu_sys.multi = true;
                menu_sys.stack.replace(MenuPage::MainMenu);
                screen = AppScreen::MainMenu;
            }
            present(&canvas_camera, origin, scale, &mut capture, settings.language);
            next_frame().await;
            continue;
        }

        if screen == AppScreen::Editor {
            show_mouse(true);
            let act = if dev_blocking {
                editor::Action::Edit
            } else {
                editor.update(pointer, &tuning, &profiles)
            };
            match act {
                editor::Action::Menu => {
                    if let Some(saved) = rules_return.take() {
                        (screen, overlay) = saved.restore(&mut menu_sys.stack, &mut gun_menu);
                    } else {
                        menu_sys.stack = editor_return.take().unwrap_or_default();
                        screen = AppScreen::MainMenu;
                    }
                    game_audio.play_ui_sfx(UiSfx::Cancel, now_clock);
                }
                editor::Action::Training => {
                    training_from_editor = true;
                    loading!("Loading Training Base...", "正在准备训练场…");
                    enter_playing(
                        Map::Training,
                        tuning,
                        targets,
                        &profiles,
                        &settings.keybinds,
                        &mut session,
                        &mut screen,
                        &mut menu_sys,
                        &mut stats,
                    );
                    game_audio.play_ui_sfx(UiSfx::Confirm, now_clock);
                }
                editor::Action::Start(setup) => {
                    loading!("Preparing Map & Match...", "正在准备地图与对局…");
                    enter_playing(
                        Map::Skirmish(setup),
                        tuning,
                        targets,
                        &profiles,
                        &settings.keybinds,
                        &mut session,
                        &mut screen,
                        &mut menu_sys,
                        &mut stats,
                    );
                    game_audio.play_ui_sfx(UiSfx::Confirm, now_clock);
                }
                editor::Action::Edit => {
                    canvas_camera.target = canvas_center;
                    canvas_camera.rotation = 0.;
                    set_camera(&canvas_camera);
                    editor.draw(pointer, settings.language, &weapons, &tuning, &profiles);
                    pixel_text::label_shadow(settings.language.text("F2 Menu","F2 设置"), 430., 1., 0.5, menu::widgets::GOLD);
                    if gun_menu.open() {
                        gun_menu.draw(pointer, &gear, &weapons, false, game_audio.volume);
                    }
                    present(&canvas_camera, origin, scale, &mut capture, settings.language);
                }
            }
            next_frame().await;
            continue;
        }

        if screen == AppScreen::MainMenu {
            show_mouse(true);
            canvas_camera.zoom=base_zoom;canvas_camera.target=canvas_center;canvas_camera.rotation=0.;
            set_camera(&canvas_camera);
            menu_sys.character=menu_sys.stack.top()==Some(MenuPage::Character);
            menu_sys.skin=selected_player_skin;
            menu::backdrop::stage(&mut menu_sys,&hero,&weapons,dt,get_time()as f32);
            menu_sys.skin=selected_player_skin;
            menu_sys.profile_name=hub.store.active().unwrap_or_default();
            if !menu_sys.naming{menu_sys.nick=online.nickname_text.clone();}
            if !dev_blocking {
                if menu_sys.stack.top() == Some(MenuPage::Multiplayer) {
                    let lan = discovery.get_or_insert_with(crate::net::lan::Lan::new);
                    let _ = lan.update(&mut None);
                    menu_sys.status = [
                        format!(
                            "附近 {} 间   {}",
                            lan.rooms.len(),
                            lan.rooms.first().map_or("", |r| r.code.as_str())
                        ),
                        online.lobby_status(),
                    ];
                } else {
                    discovery = None;
                }
                let (cmd, sfx_list) = menu_sys.draw_and_update(
                    FrameMenuContext {
                        dt,
                        pointer,
                        esc_allowed: true,
                        weapons: &weapons,
                        gear: &gear,
                        tuning: &tuning,
                        profiles: &profiles,
                        stats,
                    },
                    &mut settings,
                );
                selected_player_skin=menu_sys.skin;
                online.nickname_text.clone_from(&menu_sys.nick);
                for sfx in sfx_list {
                    game_audio.play_ui_sfx(sfx, now_clock);
                }
                match cmd {
                    MenuCommand::Hub => hub.show(),
                    MenuCommand::QuickJoin(local,code)=>{
                        online.quick_join(local,selected_player_skin,code);
                        screen=AppScreen::Online;
                        menu_sys.stack.clear();
                    }
                    MenuCommand::QuickHost(local, mode_idx) => {
                        discovery = None;
                        let _scope = crate::profile::enter(Some(std::sync::Arc::new(
                            crate::profile::Profile {
                                attachments: crate::attachments::AttachmentProfiles::local(),
                                guards: crate::profile::local(),
                                combat: balance::combat_balance(),
                                tuning,
                                targets,
                                weapons: profiles.clone(),
                            },
                        )));
                        let cfg = room_config_for_mode(mode_idx);
                        let survival_map = (mode_idx == 0).then(|| match menu_sys.landscape {
                            1 => editor::ruins::Ruin::Archipelago,
                            2 => editor::ruins::Ruin::Frost,
                            _ => editor::ruins::Ruin::Delta,
                        });
                        online.set_pending_survival_map(survival_map);
                        online.quick_with_config(local, selected_player_skin, cfg);
                        screen = AppScreen::Online;
                        menu_sys.stack.clear();
                    }
                    MenuCommand::OpenLan(mode_idx) => {
                        discovery = None;
                        loading!("Opening LAN Lobby...", "正在准备局域网大厅…");
                        online.enter_lan_with_config(selected_player_skin, room_config_for_mode(mode_idx));
                        screen = AppScreen::Online;
                        menu_sys.stack.clear();
                    }
                    MenuCommand::OpenOnline(mode_idx) => {
                        discovery = None;
                        loading!("Opening Server Lobby...", "正在准备服务器大厅…");
                        online.enter_with_config(selected_player_skin, room_config_for_mode(mode_idx));
                        screen = AppScreen::Online;
                        menu_sys.stack.clear();
                    }
                    MenuCommand::OpenEditor(opt) => {
                        return_to_codex_from_training = false;
                        loading!("Opening Tactical Editor...", "正在准备单人游戏…");
                        editor_return = Some(std::mem::take(&mut menu_sys.stack));
                        if let Some(s) = opt {
                            editor.load_setup(s);
                        }
                        screen = AppScreen::Editor;
                        menu_sys.stack.clear();
                    }
                    MenuCommand::Survival => {
                        return_to_codex_from_training = false;
                        training_from_editor = false;
                        enter_playing(
                            editor::combat::survival::solo_filled(if menu_sys.landscape==2 {editor::ruins::Ruin::Frost}else if menu_sys.landscape==1 {editor::ruins::Ruin::Archipelago}else{editor::ruins::Ruin::Delta}),
                            tuning,
                            targets,
                            &profiles,
                            &settings.keybinds,
                            &mut session,
                            &mut screen,
                            &mut menu_sys,
                            &mut stats,
                        );
                    }
                    MenuCommand::StartTraining => {
                        return_to_codex_from_training = false;
                        training_from_editor = false;
                        loading!("Loading Training Base...", "正在准备训练场…");
                        enter_playing(
                            Map::Training,
                            tuning,
                            targets,
                            &profiles,
                            &settings.keybinds,
                            &mut session,
                            &mut screen,
                            &mut menu_sys,
                            &mut stats,
                        );
                    }
                    MenuCommand::TestInTraining(kind, kit) => {
                        training_from_editor = false;
                        return_to_codex_from_training = true;
                        loading!("Loading Range Test...", "正在准备靶场试射…");
                        enter_playing(
                            Map::Training,
                            tuning,
                            targets,
                            &profiles,
                            &settings.keybinds,
                            &mut session,
                            &mut screen,
                            &mut menu_sys,
                            &mut stats,
                        );
                        equip_codex_weapon_for_training(&mut session.game, kind, kit, &profiles);
                        session.camera =
                            MapView::follow(session.game.map, session.game.camera_subject());
                        game_audio.play_ui_sfx(UiSfx::Confirm, now_clock);
                    }
                    MenuCommand::SavePreset(slot) => {
                        let res = editor::preset::save(slot, editor.setup());
                        let msg = if res.is_ok() {
                            if settings.language == Language::English {
                                format!("SLOT #{} SAVED", slot + 1)
                            } else {
                                format!("已保存至槽位 #{}", slot + 1)
                            }
                        } else {
                            settings.language.text("SAVE FAILED", "保存失败").to_owned()
                        };
                        menu_sys.deployments.show_notice(msg);
                    }
                    MenuCommand::LoadPresetToEditor(slot) => {
                        loading!("Loading Map Preset...", "正在准备地图预设…");
                        if let Ok(setup) = editor::preset::load(slot) {
                            editor_return = Some(std::mem::take(&mut menu_sys.stack));
                            editor.load_setup(setup);
                            screen = AppScreen::Editor;
                            menu_sys.stack.clear();
                        }
                    }
                    MenuCommand::PlayPreset(slot) => {
                        loading!("Loading Preset Match...", "正在准备预设对局…");
                        if let Ok(setup) = editor::preset::load(slot) {
                            editor_return = Some(std::mem::take(&mut menu_sys.stack));
                            editor.load_setup(setup);
                            enter_playing(
                                Map::Skirmish(setup),
                                tuning,
                                targets,
                                &profiles,
                                &settings.keybinds,
                                &mut session,
                                &mut screen,
                                &mut menu_sys,
                                &mut stats,
                            );
                        }
                    }
                    MenuCommand::ClearPreset(slot) => {
                        let _ = editor::preset::clear(slot);
                        menu_sys.deployments.show_notice(
                            settings
                                .language
                                .text("SLOT CLEARED", "已清空该槽位")
                                .to_owned(),
                        );
                    }
                    MenuCommand::ResetStats => {
                        stats.reset();
                        stats_dirty = false;
                        let _ = stats.save();
                    }
                    MenuCommand::SettingsChanged {
                        resolution_changed,
                        fullscreen_changed,
                    } => {
                        apply_settings_change(
                            &settings,
                            resolution_changed,
                            fullscreen_changed,
                            &mut game_audio,
                            &mut gun_menu,
                            &mut windowed_size,
                            #[cfg(target_os = "windows")]
                            &mut windowed_position,
                        );
                    }
                    MenuCommand::OpenDevWeapons => {
                        loading!("Opening Developer Mode...", "正在准备开发者模式…");
                        gun_menu.open_developer(tuning, &profiles, targets);
                    }
                    MenuCommand::Quit => {
                        let _ = stats.save();
                        let _ = settings.save();
                        std::process::exit(0);
                    }
                    _ => {}
                }
            } else {
                draw_rectangle(0.0, 0.0, WIDTH, HEIGHT, menu::widgets::SURFACE_0);
                gun_menu.draw(pointer, &gear, &weapons, false, game_audio.volume);
            }
            present(&canvas_camera, origin, scale, &mut capture, settings.language);
            next_frame().await;
            continue;
        }

        // AppScreen::Playing
        let finished = matches!(session.game.phase, Phase::Won | Phase::Lost);
        if finished && !session.match_recorded {
            session.match_recorded = true;
            stats.matches_played += 1;
            if session.game.phase == Phase::Won {
                stats.wins += 1;
            }
            if let Some(b) = &session.game.battle {
                stats.skirmish_played += 1;
                if let Map::Skirmish(setup) = session.game.map
                    && let Some(h) = setup.human()
                {
                    stats.total_kills += u32::from(b.stats[h].eliminations);
                    stats.total_deaths += u32::from(b.stats[h].deaths);
                    stats.best_match_damage = stats.best_match_damage.max(b.stats[h].damage);
                }
            } else if session.game.map == Map::Combat {
                stats.total_kills += session.game.defeated as u32;
                if session.game.phase == Phase::Lost {
                    stats.total_deaths += 1;
                }
            }
            stats_dirty = false;
            let _ = stats.save();
        }
        let flying=session.game.battle.as_ref().is_some_and(|b|b.local_in_air());
        let can_inventory = !flying && session.game.has_live_player()
            && !finished
            && !menu_sys.is_open()
            && !dev_blocking
            && !gun_menu.open();
        let mut esc_closed_inventory = false;
        if !can_inventory {
            session.inventory_ui.close(&mut session.game);
        } else {
            if settings.keybinds.is_pressed(BindAction::Inventory) || (!session.inventory_ui.open
                && settings.keybinds.is_pressed(BindAction::Interact)
                && session.game.battle.as_ref().is_some_and(|b|b.nearby_airdrop(session.game.player.pos))) {
                session.inventory_ui.toggle(&mut session.game);
                game_audio.play_ui_sfx(UiSfx::Click, now_clock);
            }
            if session.inventory_ui.open && is_key_pressed(KeyCode::Escape) {
                session.inventory_ui.close(&mut session.game);
                game_audio.play_ui_sfx(UiSfx::Click, now_clock);
                esc_closed_inventory = true;
            }
        }

        let was_menu_open = menu_sys.is_open() || dev_blocking;
        let mut esc_closed_map = false;
        if !dev_blocking
            && !menu_sys.is_open()
            && !esc_closed_inventory
            && session.atlas.is_open()
            && is_key_pressed(KeyCode::Escape)
        {
            session.atlas.close();
            esc_closed_map = true;
            game_audio.play_ui_sfx(UiSfx::Click, now_clock);
        }
        let mut just_opened_pause = false;
        if !dev_blocking
            && !menu_sys.is_open()
            && !esc_closed_inventory
            && !esc_closed_map
            && is_key_pressed(KeyCode::Escape)
        {
            menu_sys.stack.replace(MenuPage::Pause(PauseContext {
                online: false,
                is_skirmish: session.game.return_to_editor(training_from_editor),
            }));
            game_audio.play_ui_sfx(UiSfx::Click, now_clock);
            just_opened_pause = true;
        }

        let result_click = finished
            && session.game.battle.is_some()
            && !menu_sys.is_open()
            && !dev_blocking
            && is_mouse_button_pressed(MouseButton::Left);
        if finished
            && !menu_sys.is_open()
            && !dev_blocking
            && let Some(b) = &session.game.battle
            && view::handle_match_result_input(
                b,
                &mut session.result_ui,
                pointer,
                result_click,
                mouse_wheel().1,
            )
        {
            game_audio.play_ui_sfx(UiSfx::Click, now_clock);
        }
        let mut restart_match = result_click && view::REMATCH.contains(pointer);
        if result_click && view::EDIT_DEPLOYMENT.contains(pointer) {
            if stats_dirty {
                stats_dirty = false;
                let _ = stats.save();
            }
            if session
                .game
                .battle
                .as_ref()
                .is_some_and(|b| b.rules.battle().elimination)
            {
                screen = AppScreen::MainMenu;
                menu_sys.stack.replace(MenuPage::MainMenu);
            } else {
                screen = AppScreen::Editor;
                menu_sys.stack.clear();
            }
            game_audio.play_ui_sfx(UiSfx::Click, now_clock);
            next_frame().await;
            continue;
        }

        let interact = !menu_sys.is_open()
            && !dev_blocking
            && !session.inventory_ui.open
            && settings.keybinds.is_pressed(BindAction::Interact);
        if interact && session.game.can_use_target_console() {
            gun_menu.open_targets(targets);
            game_audio.play_ui_sfx(UiSfx::Click, now_clock);
        }

        let paused = menu_sys.is_open() || gun_menu.open();
        session.inventory_ui.actions.configure(settings.action_queue);
        if !paused
            && !was_menu_open
            && (restart_match
                || is_key_pressed(KeyCode::F5)
                || (finished && is_key_pressed(KeyCode::Enter)))
        {
            restart_match = true;
        }
        if !paused
            && !was_menu_open
            && matches!(session.game.map, Map::Combat | Map::Training)
            && is_key_pressed(KeyCode::F2)
        {
            let map = if session.game.map == Map::Combat {
                Map::Training
            } else {
                Map::Combat
            };
            let weapon = session.game.player.weapon.unwrap_or_default();
            loading!("Switching Arena...", "正在切换训练与战斗地图…");
            stats_dirty |= record_visit(map, &mut stats);
            session = PlaySession::launch(map, tuning, targets, &profiles, &settings.keybinds);
            if map == Map::Combat {
                session.game.player.equip(weapon);
            }
            game_audio.play_ui_sfx(UiSfx::Click, now_clock);
        }

        if !paused {game_audio.air(&session.game);}
        let inv_open = session.inventory_ui.open;
        let (mut show_map,pointer)=session.atlas.update(!paused && !was_menu_open && !inv_open && !finished && !session.game.battle.as_ref().is_some_and(|b|b.is_prep_phase()),
            settings.keybinds.is_pressed(BindAction::Map),
            settings.keybinds.is_down(BindAction::Attack) || settings.keybinds.is_down(BindAction::Aim),pointer);
        session.map_used=session.atlas.blocked && !show_map;
        if show_map {show_mouse(true);session.ping_wheel.open=false;session.ping_wheel.holding=false;}
        let seat = match session.game.map {
            Map::Skirmish(s) => s.human().unwrap_or(0),
            _ => 0,
        };
        view::atlas::input(&mut session.game, show_map, pointer, seat);
        let picking_respawn_early = session.game.battle.as_ref().is_some_and(|b| {
            b.is_prep_phase() || (b.is_deathmatch() && b.human_respawn_remaining().is_some())
        });
        let can_spectate = !paused
            && !was_menu_open
            && !finished
            && !inv_open
            && !show_map
            && !picking_respawn_early
            && !session.game.has_live_player()
            && matches!(session.game.map, Map::Skirmish(_));
        if can_spectate {
            if is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::V) {
                session.spectator_free_cam = !session.spectator_free_cam;
                if session.spectator_free_cam {
                    session.spectator_pos = session.camera.offset + vec2(WIDTH, HEIGHT) * 0.5;
                } else {
                    session.spectator_zoom = 1.0;
                    session.spectator_target_zoom = 1.0;
                    session.game.refresh_fog();
                }
                game_audio.play_ui_sfx(UiSfx::Click, now_clock);
            }
            if is_key_pressed(KeyCode::Tab)
                && let Some(b) = &mut session.game.battle
            {
                if session.spectator_free_cam {
                    session.spectator_free_cam = false;
                    session.spectator_zoom = 1.0;
                    session.spectator_target_zoom = 1.0;
                } else {
                    b.next_observer();
                }
                session.game.refresh_fog();
                game_audio.play_ui_sfx(UiSfx::Click, now_clock);
            }
            if session.spectator_free_cam {
                let mut pan = movement(&settings.keybinds);
                if is_key_down(KeyCode::Up) {
                    pan.y -= 1.0;
                }
                if is_key_down(KeyCode::Down) {
                    pan.y += 1.0;
                }
                if is_key_down(KeyCode::Left) {
                    pan.x -= 1.0;
                }
                if is_key_down(KeyCode::Right) {
                    pan.x += 1.0;
                }
                if pan != Vec2::ZERO {
                    let boost = if is_key_down(KeyCode::LeftShift)
                        || is_key_down(KeyCode::RightShift)
                    {
                        1.8
                    } else {
                        1.0
                    };
                    let speed = 220.0 * boost / session.spectator_zoom.max(0.35);
                    let world_size = session
                        .game
                        .battle
                        .as_ref()
                        .map_or(WIDTH, |b| b.board.size());
                    session.spectator_pos = (session.spectator_pos
                        + pan.normalize() * speed * dt)
                        .clamp(Vec2::ZERO, Vec2::splat(world_size));
                }
                let wheel = mouse_wheel().1;
                if wheel.abs() > 0.01 {
                    let notch = if wheel.abs() > 10.0 {
                        (wheel / 120.0).clamp(-2.0, 2.0)
                    } else {
                        wheel.clamp(-2.0, 2.0)
                    };
                    session.spectator_target_zoom =
                        (session.spectator_target_zoom * 1.08_f32.powf(notch)).clamp(0.35, 2.2);
                }
            }
        }
        let free_cam_active = !session.game.has_live_player()
            && session.spectator_free_cam
            && !picking_respawn_early
            && !matches!(session.game.phase, Phase::Won | Phase::Lost)
            && matches!(session.game.map, Map::Skirmish(_));

        if !paused {
            if free_cam_active {
                let z_blend = 1.0 - (-10.0 * dt).exp();
                session.spectator_zoom +=
                    (session.spectator_target_zoom - session.spectator_zoom) * z_blend;
                session.camera.offset = session.spectator_pos - vec2(WIDTH, HEIGHT) * 0.5;
                session.camera.zoom = session.spectator_zoom;
            } else {
                session.camera.zoom = 1.0;
                follow_player(
                    &mut session.camera,
                    &session.game,
                    session.game.camera_subject(),
                    session.game.has_live_player() && !show_map,
                    pointer,
                    dt,
                );
            }
        } else {
            session.camera_shake = CameraShake::default();
        }
        let mut world_view = frame_view(
            session.camera,
            &mut session.camera_shake,
            settings.camera_rotation,
            dt,
        );
        let mouse_target = world_view.pointer_target(session.game.map, pointer);
        let mouse_in_arena = mouse_target.is_some();
        let equip = (session.game.map == Map::Combat)
            .then(weapon_selection)
            .flatten();
        let selected_weapon = equip.or(session.game.player.weapon);
        let holding_throwable = equip.is_none() && session.game.player.active_throwable().is_some();
        let firearm =
            selected_weapon.is_some_and(|kind| kind.magazine_fed() || kind == WeaponKind::Shotgun);
        let firearm_pointer = (firearm || holding_throwable) && Rect::new(0., 0., WIDTH, HEIGHT).contains(pointer);
        let accepts_attack = firearm_pointer
            || mouse_in_arena
            || holding_throwable
            || selected_weapon == Some(WeaponKind::Spear)
            || selected_weapon == Some(WeaponKind::Dagger)
                && profiles.dagger.enabled(Module::Throw);

        let attack_bind = settings.keybinds.get(BindAction::Attack);
        let raw_atk_down = attack_bind.is_down();
        let raw_atk_pressed = attack_bind.is_pressed();
        let mut training_map_input = false;
        if session.game.drill().is_some()
            && !paused
            && !was_menu_open
            && !restart_match
            && !inv_open
        {
            let hit = view::facility::hit(session.game.drill().unwrap(), pointer, show_map);
            training_map_input = show_map;
            if let Some((nav, i)) = hit
                && is_mouse_button_pressed(MouseButton::Left)
            {
                if !nav && i == 3 && session.game.drill().unwrap().room == 1 {
                    gun_menu.open_targets(targets);
                } else if view::facility::activate(&mut session.game, nav, i, &mut show_map) {
                    session.atlas.close();
                    session.map_used = true;
                    session.camera =
                        MapView::follow(session.game.map, session.game.camera_subject());
                }
            }
            let mut next_skin = None;
            if is_key_pressed(KeyCode::F6) || is_key_pressed(KeyCode::RightBracket) {
                next_skin = Some(selected_player_skin.next());
            } else if is_key_pressed(KeyCode::LeftBracket) {
                next_skin = Some(selected_player_skin.prev());
            } else if show_map
                && session.game.drill().unwrap().room == 0
                && is_mouse_button_pressed(MouseButton::Left)
            {
                next_skin = skin_click(selected_player_skin, pointer);
            }
            if let Some(skin) = next_skin {
                selected_player_skin = skin;
                session.game.player_skin = skin;
                game_audio.play_ui_sfx(UiSfx::Click, now_clock);
            }
        }
        apply_skin(&mut session.game, selected_player_skin);
        let trigger_captured = session.ui_holds_trigger;
        if !raw_atk_down {
            session.ui_holds_trigger = false;
        } else if paused || was_menu_open || restart_match || inv_open || training_map_input || show_map || session.map_used {
            session.ui_holds_trigger = true;
        }
        let wheel_blocks_input = session.ping_wheel.open;
        let atk_allowed = !inv_open
            && !wheel_blocks_input
            && !training_map_input
            && (!attack_bind.is_mouse() || accepts_attack);
        let atk_pressed = !session.ui_holds_trigger
            && atk_allowed
            && (raw_atk_pressed || (raw_atk_down && !session.atk_was_down));
        let atk_held = !session.ui_holds_trigger && atk_allowed && raw_atk_down;
        let atk_released = !paused
            && !was_menu_open
            && !restart_match
            && !inv_open
            && !(session.game.drill().is_some() && (trigger_captured || training_map_input))
            && session.atk_was_down
            && !raw_atk_down;
        session.atk_was_down = raw_atk_down;

        let aim_bind = settings.keybinds.get(BindAction::Aim);
        let aim_pressed = !paused
            && !was_menu_open
            && !restart_match
            && !inv_open
            && !training_map_input
            && aim_bind.is_pressed();
        let charge = !training_map_input && !inv_open && (aim_bind.is_down() || aim_pressed);
        if !inv_open
            && (mouse_in_arena || firearm_pointer)
            && (firearm
                || holding_throwable
                || mouse != last_mouse
                || atk_pressed
                || atk_held
                || atk_released
                || charge)
        {
            session.mouse_aim = true;
        }
        last_mouse = mouse;
        let aim_target = if session.mouse_aim && (mouse_in_arena || firearm_pointer) {
            session.last_pointer_target = mouse_target;
            Some(AimTarget::Screen(pointer, world_view))
        } else if session.mouse_aim && (firearm || holding_throwable) {
            session
                .last_pointer_target
                .filter(|point| session.game.map.contains_world(*point))
                .map(AimTarget::World)
        } else {
            None
        };

        session.game.dev_overlay = gun_menu.overlay_options();
        let is_cp = session.game.battle.as_ref().is_some_and(|b| {
            b.rules.play_mode == editor::combat::PlayMode::ControlPoint
        });
        if !paused && !was_menu_open && !finished && !restart_match {
            let picking_respawn = session.game.battle.as_ref().is_some_and(|b| {
                b.human().is_some()
                    && (b.is_prep_phase()
                        || (b.is_deathmatch() && b.human_respawn_remaining().is_some()))
            });
            if picking_respawn && !show_map {
                let confirm_clicked = is_mouse_button_pressed(MouseButton::Left)
                    && session
                        .game
                        .battle
                        .as_ref()
                        .is_some_and(|b| view::respawn_confirm_hit(b, pointer));
                let confirm_key = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space);
                if confirm_clicked || confirm_key {
                    if confirm_clicked {
                        session.ui_holds_trigger = true;
                    }
                    let deployed = session
                        .game
                        .battle
                        .as_mut()
                        .is_some_and(|b| b.request_human_respawn());
                    game_audio.play_ui_sfx(
                        if deployed { UiSfx::Confirm } else { UiSfx::Click },
                        now_clock,
                    );
                } else if session
                    .game
                    .battle
                    .as_ref()
                    .is_some_and(|b| b.rules.battle().elimination)
                {
                    if is_mouse_button_pressed(MouseButton::Left)
                        && let Some(b) = session.game.battle.as_mut()
                        && let Some(choice) = view::respawn_spawn_hit(b, pointer)
                    {
                        session.ui_holds_trigger = true;
                        b.set_human_spawn_choice(choice);
                    }
                } else if is_cp {
                    if is_mouse_button_pressed(MouseButton::Left)
                        && let Some(item) = view::shop_picker_hit(pointer)
                    {
                        session.ui_holds_trigger = true;
                        let bought = session
                            .game
                            .battle
                            .as_mut()
                            .is_some_and(|b| b.buy_human_shop_item(item));
                        game_audio.play_ui_sfx(
                            if bought { UiSfx::Confirm } else { UiSfx::Click },
                            now_clock,
                        );
                    }
                } else {
                    let mut picked = None;
                    let mut picked_throwable = None;
                    if is_mouse_button_pressed(MouseButton::Left) {
                        if let Some(w) = view::respawn_picker_hit(pointer) {
                            picked = Some(w);
                            session.ui_holds_trigger = true;
                        } else if let Some(g) = view::respawn_throwable_hit(pointer) {
                            picked_throwable = Some(g);
                            session.ui_holds_trigger = true;
                        } else if let Some(b) = &mut session.game.battle
                            && let Some(choice) = view::respawn_spawn_hit(b, pointer)
                        {
                            session.ui_holds_trigger = true;
                            if b.set_human_spawn_choice(choice) {
                                game_audio.play_ui_sfx(UiSfx::Click, now_clock);
                            }
                        }
                    } else {
                        let list = editor::combat::skirmish_weapons();
                        let hotkeys = [
                            KeyCode::Key1,
                            KeyCode::Key2,
                            KeyCode::Key3,
                            KeyCode::Key4,
                            KeyCode::Key5,
                            KeyCode::Key6,
                            KeyCode::Key7,
                            KeyCode::Key8,
                            KeyCode::Key9,
                            KeyCode::Key0,
                        ];
                        for (idx, &key) in hotkeys.iter().enumerate() {
                            if is_key_pressed(key)
                                && let Some(&w) = list.get(idx)
                            {
                                picked = Some(w);
                                break;
                            }
                        }
                    }
                    if let Some(w) = picked
                        && let Some(b) = &mut session.game.battle
                    {
                        if b.set_human_respawn_weapon(w) {
                            game_audio.play_ui_sfx(UiSfx::Click, now_clock);
                        }
                    }
                    if let Some(g) = picked_throwable
                        && let Some(b) = &mut session.game.battle
                    {
                        b.set_human_respawn_throwable(g);
                        game_audio.play_ui_sfx(UiSfx::Click, now_clock);
                    }
                }
            } else if !inv_open
                && !show_map
                && session.game.has_live_player()
                && let Some(b) = &mut session.game.battle
                && b.rules.play_mode != editor::combat::PlayMode::Legacy
            {
                let world_max = (b.board.size() - 8.0).max(16.0);
                let ping_pos = world_view
                    .pointer_target(session.game.map, pointer)
                    .unwrap_or_else(|| world_view.world_at(pointer).clamp(vec2(8.0, 8.0), Vec2::splat(world_max)));
                if is_mouse_button_pressed(MouseButton::Middle) {
                    session.ping_wheel.holding = true;
                    session.ping_wheel.open = false;
                    session.ping_wheel.hold_time = 0.0;
                    session.ping_wheel.origin_screen = pointer;
                    session.ping_wheel.origin_world = ping_pos;
                    session.ping_wheel.hovered_sector = None;
                }
                if session.ping_wheel.holding {
                    if is_mouse_button_down(MouseButton::Middle) {
                        session.ping_wheel.hold_time += dt;
                        if session.ping_wheel.hold_time >= 0.18
                            || pointer.distance(session.ping_wheel.origin_screen) >= 12.0
                        {
                            session.ping_wheel.open = true;
                            let center = view::ping_wheel_center(session.ping_wheel.origin_screen);
                            session.ping_wheel.hovered_sector =
                                view::ping_wheel_sector_from_delta(pointer - center);
                        }
                    } else {
                        if session.ping_wheel.open {
                            if let Some(sec) = session.ping_wheel.hovered_sector {
                                let sig = view::PING_WHEEL_SECTORS[sec];
                                if b.send_human_team_message(editor::ai::TeamPacket::quick(
                                    sig,
                                    Some(session.ping_wheel.origin_world),
                                    None,
                                )) {
                                    game_audio.play_ui_sfx(UiSfx::Confirm, now_clock);
                                }
                            }
                        } else if now_clock - session.ping_wheel.last_click_time <= 0.34 {
                            if b.upgrade_human_recent_ping(editor::ai::TeamPacket::quick(
                                editor::ai::TeamSignal::FocusTarget,
                                Some(session.ping_wheel.origin_world),
                                None,
                            )) {
                                game_audio.play_ui_sfx(UiSfx::Confirm, now_clock);
                            }
                            session.ping_wheel.last_click_time = -10.0;
                        } else {
                            if b.send_human_team_message(editor::ai::TeamPacket::quick(
                                editor::ai::TeamSignal::EnemySpotted,
                                Some(session.ping_wheel.origin_world),
                                None,
                            )) {
                                game_audio.play_ui_sfx(UiSfx::Click, now_clock);
                            }
                            session.ping_wheel.last_click_time = now_clock;
                        }
                        session.ping_wheel.holding = false;
                        session.ping_wheel.open = false;
                        session.ping_wheel.hovered_sector = None;
                    }
                }
                let packet = if is_key_pressed(KeyCode::Z) {
                    Some(editor::ai::TeamPacket::quick(
                        editor::ai::TeamSignal::EnemySpotted,
                        Some(ping_pos),
                        None,
                    ))
                } else if is_key_pressed(KeyCode::X) {
                    Some(editor::ai::TeamPacket::quick(
                        editor::ai::TeamSignal::NeedBackup,
                        Some(session.game.player.pos),
                        None,
                    ))
                } else if is_key_pressed(KeyCode::C) && !b.board.deep(session.game.player.pos) {
                    let zone_pos = b
                        .zones
                        .first()
                        .map_or(ping_pos, |z| z.pos);
                    Some(editor::ai::TeamPacket::quick(
                        editor::ai::TeamSignal::PushZone,
                        Some(if mouse_in_arena { ping_pos } else { zone_pos }),
                        None,
                    ))
                } else {
                    None
                };
                if let Some(pkt) = packet
                    && b.send_human_team_message(pkt)
                {
                    game_audio.play_ui_sfx(UiSfx::Click, now_clock);
                }
                if is_key_pressed(KeyCode::G)
                    && session.game.player.loadout.slots[session.game.player.loadout.active].is_some()
                {
                    let spare_slot = if session.game.player.loadout.active == 0 {
                        grenade::SLOT_PRIMARY_2
                    } else {
                        grenade::SLOT_PRIMARY_1
                    };
                    if let Some(spare) = session.game.player.loadout.slots[spare_slot].take() {
                        let drop_pos = session.game.player.pos
                            + session.game.player.aim.normalize_or_zero() * 18.0;
                        b.push_popped_drop(
                            session.game.player.pos,
                            drop_pos,
                            editor::combat::DropItem::Slot(spare),
                        );
                        b.sync_human_loadout(session.game.player.loadout);
                        let _ = b.send_human_team_message(editor::ai::TeamPacket::quick(
                            editor::ai::TeamSignal::LootDrop,
                            Some(drop_pos),
                            None,
                        ));
                        game_audio.play_ui_sfx(UiSfx::Confirm, now_clock);
                    }
                }
            } else {
                session.ping_wheel.holding = false;
                session.ping_wheel.open = false;
                session.ping_wheel.hovered_sector = None;
            }
            let switch_slot = if !inv_open && !picking_respawn && session.game.has_live_player() {
                if settings.keybinds.is_pressed(BindAction::Slot1) {
                    Some(0)
                } else if settings.keybinds.is_pressed(BindAction::Slot2) {
                    Some(1)
                } else if settings.keybinds.is_pressed(BindAction::Slot3) {
                    Some(2)
                } else if settings.keybinds.is_pressed(BindAction::Slot4) {
                    Some(3)
                } else {
                    None
                }
            } else {
                None
            };
            let scroll_slot = if !inv_open
                && !session.ping_wheel.open
                && !picking_respawn
                && session.game.has_live_player()
                && switch_slot.is_none()
            {
                let wheel = mouse_wheel().1;
                if wheel > 0.01 {
                    -1
                } else if wheel < -0.01 {
                    1
                } else {
                    0
                }
            } else {
                0
            };
            let mut input = if flying {
                if !show_map {
                    let delta = pointer - view::airlift::FOCUS;
                    if delta.length_squared() >= 16.0 {
                        session.last_air_aim = Some(delta.normalize());
                    }
                }
                let air_aim = session.last_air_aim.or_else(|| {
                    session
                        .game
                        .battle
                        .as_ref()
                        .and_then(|b| b.flight())
                        .map(|r| r.axis())
                });
                Controls {
                    air_aim,
                    ..combat_input(&settings.keybinds, false)
                }
            } else if show_map || session.map_used {
                Controls::default()
            } else {
                Controls {
                    aim_at: aim_target,
                    attack: atk_held,
                    attack_pressed: atk_pressed,
                    attack_released: atk_released,
                    charge,
                    aim_pressed,
                    pick_up: !inv_open && interact,
                    equip: if inv_open { None } else { equip },
                    switch_slot,
                    scroll_slot,
                    ..combat_input(&settings.keybinds, inv_open)
                }
            };
            if flying || !session.game.has_live_player() || picking_respawn {
                session.inventory_ui.actions.reset();
            } else if !show_map && !session.map_used && !session.ping_wheel.open {
                let hp = session.game.battle.as_ref().and_then(|b| b.human()).map_or(0., |f| f.hp);
                if let Some(action) = session.inventory_ui.actions.update(
                    &session.game, &settings, &mut input, !inv_open, hp, None,
                ) {
                    action.apply(&mut session.game);
                }
            }
            let mut using=session.game.player.inventory.treatment.using;
            let mut panes = session
                .game
                .battle
                .as_ref()
                .map_or(0, |b| b.shattered.len());
            session.game.advance_frame(get_frame_time(), input, |game| {
                stats_dirty |= record_peak(game, &mut stats);
                if let Some(b) = &game.battle {
                    let listener = game.camera_subject();
                    {
                        for &event in &b.sound_events {
                            if event.source.is_some_and(|i| i != 0)
                                || matches!(
                                    event.kind,
                                    crate::sound_print::SoundKind::Crate
                                        | crate::sound_print::SoundKind::Explosion
                                )
                                || matches!(
                                        event.kind,
                                        crate::sound_print::SoundKind::WalkStep
                                            | crate::sound_print::SoundKind::RunStep
                                    )
                            {
                                let mut event=event;
                                if event.source.and_then(|i|b.fighters.get(i)?.as_ref()).is_some_and(|f|f.loadout.active_attachments().suppressed())
                                    && matches!(event.kind,crate::sound_print::SoundKind::Gunshot|crate::sound_print::SoundKind::HeavyShot){event.door=4;}
                                game_audio.exercise(&b.board, listener, event, world_view);
                            }
                        }
                    }
                    for &(id, _) in b.shattered.iter().skip(panes) {
                        let pos = crate::editor::board::center(
                            b.board.house_panes()[id as usize],
                        );
                        game_audio.glass(&b.board, listener, pos, world_view);
                    }
                    panes = b.shattered.len();
                    {
                        for &tile in &b.destroyed_tiles {
                            let at=crate::editor::board::center(tile);
                            game_audio.exercise(&b.board,listener,crate::sound_print::SoundEvent::new(None,at,crate::sound_print::SoundKind::Crate),world_view);
                        }
                        if let Some((_,_,1,_))=using && game.player.inventory.treatment.using.is_none() {game_audio.item();}
                        using=game.player.inventory.treatment.using;
                    }
                    for &(id, cue) in &b.cues {
                        let f = b.fighters[id].as_ref().unwrap();
                        if !matches!(
                            cue,
                            crate::editor::combat::WeaponCue::Gun(
                                carbine::CarbineSound::Shot | carbine::CarbineSound::SuppressedShot
                            )
                                | crate::editor::combat::WeaponCue::Action(
                                    SoundCue::ShotgunBlast
                                        | SoundCue::SuppressedShotgunBlast
                                        | SoundCue::Footstep { .. }
                                        | SoundCue::Jump
                                        | SoundCue::Land
                                )
                        ) {
                            let event = crate::sound_print::SoundEvent::new(
                                Some(id),
                                f.pos,
                                crate::sound_print::SoundKind::Reload,
                            );
                            if let Some((a, _)) = crate::sound_print::propagate_sound_on_board(
                                &b.board, listener, event,
                            ) {
                                game_audio.play_rival(cue, f.slot.weapon, a, listener, game.time);
                            }
                        }
                    }
                }
                for &cue in &game.carbine_effects.sounds {
                    if matches!(
                        cue,
                        carbine::CarbineSound::Shot | carbine::CarbineSound::SuppressedShot
                    ) {
                        if let Some(w) = game.player.weapon {
                            shot_shake(&mut session.camera_shake, game, w);
                        }
                    }
                    if matches!(cue, carbine::CarbineSound::Shot)
                        && game.player.loadout.active_attachments().suppressed()
                    {
                        game_audio.suppressed_shot();
                    } else {
                        game_audio.play_carbine(
                            cue,
                            game.player.weapon,
                            game.player.pos,
                            game.time,
                        );
                    }
                }
                let listener = game.camera_subject();
                for &cue in &game.sounds {
                    match cue {
                        SoundCue::CrossbowFire => {
                            shot_shake(&mut session.camera_shake, game, WeaponKind::Crossbow)
                        }
                        SoundCue::ShotgunBlast | SoundCue::SuppressedShotgunBlast => {
                            shot_shake(&mut session.camera_shake, game, WeaponKind::Shotgun);
                        }
                        SoundCue::FragExplode { pos } => {
                            let prox = (1.0 - pos.distance(listener) / 240.0).clamp(0.0, 1.0);
                            if prox > 0.05 {
                                session.camera_shake.start(5.5 * prox, 0.24);
                            }
                        }
                        _ => {}
                    }
                    if matches!(cue, SoundCue::SpearPickup) && game.battle.is_some() {
                        if !game
                            .battle
                            .as_ref()
                            .unwrap()
                            .sound_events
                            .iter()
                            .any(|s| s.door != 0 && s.source == Some(0))
                        {
                            game_audio.item();
                        }
                        continue;
                    }
                    if !(game.battle.is_some() && matches!(cue, SoundCue::FragExplode { .. })
                        || matches!(cue, SoundCue::Footstep { .. }) && game.battle.is_some())
                    {
                        if matches!(cue, SoundCue::ShotgunBlast | SoundCue::CrossbowFire)
                            && game.player.loadout.active_attachments().suppressed()
                        {
                            game_audio.suppressed_shot();
                        } else {
                            game_audio.play_cue(cue, listener, game.time);
                        }
                    }
                }
            });
            if input.cycle_fire_mode {
                view::trigger_fire_mode_toast(&session.game);
            }
            {
                use crate::editor::combat::survival::airlift::Phase as AirPhase;
                let cur_air = session.game.battle.as_ref().and_then(|b| {
                    let slot = b.inventory_owner()?;
                    b.flight()?.rider(slot).map(|a| a.phase)
                });
                match (session.prev_airlift_phase, cur_air) {
                    (Some(AirPhase::Cabin), Some(AirPhase::Freefall)) => {
                        game_audio.play_airlift_sfx(0);
                    }
                    (Some(AirPhase::Freefall), Some(AirPhase::Canopy)) => {
                        game_audio.play_airlift_sfx(1);
                    }
                    (Some(AirPhase::Canopy | AirPhase::Freefall), None)
                        if session.game.has_live_player() =>
                    {
                        game_audio.play_airlift_sfx(2);
                    }
                    _ => {}
                }
                session.prev_airlift_phase = cur_air;
            }
            if picking_respawn_early
                && session.game.has_live_player()
                && session
                    .game
                    .battle
                    .as_ref()
                    .is_some_and(|b| b.rules.battle().elimination)
            {
                session.camera = MapView::follow(session.game.map, session.game.camera_subject());
                world_view = session.camera;
            }
        } else {
            session.game.suspend_input();
            session.ping_wheel.holding = false;
            session.ping_wheel.open = false;
            session.ping_wheel.hovered_sector = None;
        }

        let playing = matches!(session.game.phase, Phase::Incoming | Phase::Fighting) && !paused;
        let cursor = (session.game.has_live_player()
            && playing
            && !inv_open
            && !training_map_input && !show_map
            && !session.ping_wheel.open
            && (mouse_in_arena || firearm_pointer))
            .then_some(pointer);
        show_mouse(cursor.is_none() && !session.ping_wheel.open);

        session.game.dev_overlay = gun_menu.overlay_options();
        crate::menu::widgets::set_hud_overlay_state(
            inv_open && !paused && !dev_blocking && !finished && session.game.has_live_player(),
            show_map,
        );
        session.game.with_render_pose(|render| {
            view::draw_match(
                &mut canvas_camera,
                base_zoom,
                canvas_center,
                &hero,
                &gear,
                &mut fog_renderer,
                render,
                &weapons,
                paused,
                (cursor, pointer),
                world_view,
                settings.language,
                (show_map, &settings.keybinds),
                &session.ping_wheel,
                (free_cam_active, session.spectator_zoom),
                &mut session.minimap_cache,
                session.result_ui,
            )
        });

        if inv_open && !paused && !dev_blocking && session.game.has_live_player() && !finished {
            session.inventory_ui.update_and_draw(
                &mut session.game,
                &weapons,
                &gear,
                settings.language,
                pointer,
                was_menu_open,
            );
        }

        if !paused && !finished && !show_map && session.game.has_live_player() {
            session.inventory_ui.actions.draw(&session.game, settings.language, inv_open);
        }
        if menu_sys.is_open() && !dev_blocking {
            let (cmd, sfx_list) = menu_sys.draw_and_update(
                FrameMenuContext {
                    dt,
                    pointer,
                    esc_allowed: !just_opened_pause,
                    weapons: &weapons,
                    gear: &gear,
                    tuning: &tuning,
                    profiles: &profiles,
                    stats,
                },
                &mut settings,
            );
            for sfx in sfx_list {
                game_audio.play_ui_sfx(sfx, now_clock);
            }
            match cmd {
                MenuCommand::Hub => hub.show(),
                MenuCommand::Resume => menu_sys.stack.clear(),
                MenuCommand::Restart => {
                    restart_match = true;
                    menu_sys.stack.clear();
                }
                MenuCommand::ReturnToEditor => {
                    if stats_dirty {
                        stats_dirty = false;
                        let _ = stats.save();
                    }
                    return_to_codex_from_training = false;
                    screen = AppScreen::Editor;
                    menu_sys.stack.clear();
                }
                MenuCommand::ReturnToMainMenu => {
                    if stats_dirty {
                        stats_dirty = false;
                        let _ = stats.save();
                    }
                    screen = AppScreen::MainMenu;
                    rules_return = None;
                    editor_return = None;
                    menu_sys.stack.replace(MenuPage::MainMenu);
                    if return_to_codex_from_training {
                        return_to_codex_from_training = false;
                        menu_sys.stack.push(MenuPage::Codex);
                    }
                }
                MenuCommand::OpenDevWeapons => {
                    loading!("Opening Developer Mode...", "正在准备开发者模式…");
                    gun_menu.open_developer(tuning, &profiles, targets);
                }
                MenuCommand::SettingsChanged {
                    resolution_changed,
                    fullscreen_changed,
                } => {
                    apply_settings_change(
                        &settings,
                        resolution_changed,
                        fullscreen_changed,
                        &mut game_audio,
                        &mut gun_menu,
                        &mut windowed_size,
                        #[cfg(target_os = "windows")]
                        &mut windowed_position,
                    );
                }
                MenuCommand::Quit => {
                    let _ = stats.save();
                    let _ = settings.save();
                    std::process::exit(0);
                }
                _ => {}
            }
        }
        if gun_menu.open() {
            gun_menu.draw(
                pointer,
                &gear,
                &weapons,
                session.game.battle.is_some(),
                game_audio.volume,
            );
        }

        if restart_match {
            if stats_dirty {
                stats_dirty = false;
                let _ = stats.save();
            }
            loading!("Restarting Match...", "正在重新准备对局…");
            session = PlaySession::launch(
                session.game.restart_map(),
                tuning,
                targets,
                &profiles,
                &settings.keybinds,
            );
            menu_sys.stack.clear();
            game_audio.play_ui_sfx(UiSfx::Click, now_clock);
        }

        present(&canvas_camera, origin, scale, &mut capture, settings.language);
        next_frame().await;
    }
}

pub(crate) fn frame_view(
    camera: MapView,
    shake: &mut CameraShake,
    rotation: bool,
    dt: f32,
) -> MapView {
    let view = MapView {
        rotation: if rotation { shake.rotation() } else { 0. },
        ..camera.pixel_aligned()
    };
    shake.advance(dt);
    view
}

pub(crate) fn follow_player(
    camera: &mut MapView,
    game: &Game,
    focus: Vec2,
    live: bool,
    pointer: Vec2,
    dt: f32,
) {
    let mut target = MapView::follow(game.map, focus);
    camera.zoom = 1.;
    if live
        && let Some(w) = game.player.weapon
        && let Some(settings) = game.player.gun_for(w)
    {
        let progress = match w {
            WeaponKind::Shotgun => game.player.shotgun.aim.pose_progress(),
            WeaponKind::Crossbow => game.player.crossbow.aim.pose_progress(),
            _ => game.player.carbine.aim.pose_progress(),
        };
        camera.zoom = 1. + progress * (settings[Field::Zoom] - 1.);
        let reach = settings[Field::AimLook];
        target.offset = focus - vec2(WIDTH, HEIGHT) * 0.5 + ads_lead(pointer, reach, progress);
    }
    if let Map::Skirmish(setup) = game.map {
        let half = vec2(WIDTH, HEIGHT) * 0.5;
        let limit = half / camera.zoom;
        let size = Vec2::splat(setup.board.size());
        let lo = (limit - Vec2::splat(8.)).min(size * 0.5);
        target.offset = (target.offset + half).clamp(lo, size - lo) - half;
    }
    camera.ease_toward(target, game.map, dt);
}

fn ads_lead(pointer: Vec2, reach: f32, progress: f32) -> Vec2 {
    let delta = pointer - vec2(WIDTH, HEIGHT) * 0.5;
    (delta / (WIDTH.min(HEIGHT) * 0.5 - 1.)).clamp_length_max(1.)
        * reach
        * progress
        * balance::combat_balance().ads_view
}

#[test]
fn radial_ads_reaches_all_edges() {
    let center = vec2(WIDTH, HEIGHT) * 0.5;
    for i in 0..24 {
        let d = Vec2::from_angle(i as f32 * std::f32::consts::PI / 12.);
        let edge = (center / d.abs()).min_element();
        let lead = ads_lead(center + d * edge, 320., 1.);
        assert!((lead.length() - 320. * balance::combat_balance().ads_view).abs() < 0.001);
        assert!(lead.length() > (center / 4.).length());
    }
}

fn present(
    canvas_camera: &Camera2D,
    origin: Vec2,
    scale: f32,
    capture: &mut capture::Capture,
    language: Language,
) {
    set_default_camera();
    clear_background(menu::widgets::SURFACE_0);
    draw_texture_ex(
        &canvas_camera
            .render_target
            .as_ref()
            .expect("canvas initialized")
            .texture,
        origin.x,
        origin.y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(WIDTH, HEIGHT) * scale),
            flip_y: true,
            ..Default::default()
        },
    );
    capture.update(
        &canvas_camera.render_target.as_ref().unwrap().texture,
        origin,
        scale,
        language,
    );
}

fn weapon_selection() -> Option<WeaponKind> {
    let keys = [
        KeyCode::Key1,
        KeyCode::Key2,
        KeyCode::Key3,
        KeyCode::Key4,
        KeyCode::Key5,
        KeyCode::Key6,
        KeyCode::Key7,
        KeyCode::Key8,
        KeyCode::Key9,
        KeyCode::Key0,
    ];
    keys.into_iter()
        .zip(WeaponKind::ALL)
        .find_map(|(key, kind)| is_key_pressed(key).then_some(kind))
}

pub(crate) fn combat_input(keys: &KeyBindings, inventory_open: bool) -> Controls {
    Controls {
        movement: movement(keys),
        run: keys.is_down(BindAction::Run),
        jump: keys.is_pressed(BindAction::Jump),
        dive: keys.is_down(BindAction::Dive),
        reload: !inventory_open && keys.is_pressed(BindAction::Reload),
        cycle_fire_mode: !inventory_open && keys.is_pressed(BindAction::FireMode),
        pick_up: !inventory_open && keys.is_pressed(BindAction::Interact),
        ..Default::default()
    }
}

pub(crate) fn shot_shake(shake: &mut CameraShake, game: &Game, weapon: WeaponKind) {
    if weapon == WeaponKind::Crossbow {
        shake.start(game.player.crossbow.settings[Field::CameraShake], 0.12);
    } else if weapon == WeaponKind::Shotgun {
        shake.start(game.player.shotgun.settings[Field::CameraShake], 0.16);
    } else if weapon.magazine_fed() {
        shake.start(game.player.carbine.settings[Field::CameraShake], 0.12);
    }
}

fn movement(keybinds: &KeyBindings) -> Vec2 {
    let right = keybinds.is_down(BindAction::MoveRight);
    let left = keybinds.is_down(BindAction::MoveLeft);
    let down = keybinds.is_down(BindAction::MoveDown);
    let up = keybinds.is_down(BindAction::MoveUp);
    vec2(
        f32::from(right) - f32::from(left),
        f32::from(down) - f32::from(up),
    )
    .normalize_or_zero()
}

fn room_config_for_mode(mode_idx: usize) -> crate::net::protocol::RoomConfig {
    match mode_idx {
        0 => crate::net::protocol::RoomConfig {
            survival: true,
            control_point: false,
            fog_of_war: true,
            ..crate::net::protocol::RoomConfig::default()
        },
        2 => crate::net::protocol::RoomConfig::training(),
        _ => crate::net::protocol::RoomConfig {
            survival: false,
            control_point: false,
            fog_of_war: true,
            ..crate::net::protocol::RoomConfig::default()
        },
    }
}

fn viewport(mode: ScaleMode, dpi: f32) -> (Vec2, f32) {
    let dpi = dpi.max(1.0);
    let win = vec2(screen_width(), screen_height());
    let (origin, scale) = fit_viewport(mode, win * dpi);
    (origin / dpi, scale / dpi)
}

pub(crate) fn fit_viewport(mode: ScaleMode, window_size: Vec2) -> (Vec2, f32) {
    let logical_size = vec2(WIDTH, HEIGHT);
    let fit = (window_size / logical_size).min_element().max(0.01);
    let scale = match mode {
        ScaleMode::IntegerNearest if fit >= 1.0 => fit.floor(),
        _ => fit,
    };
    (
        (window_size - logical_size * scale)
            .mul_add(Vec2::splat(0.5), Vec2::ZERO)
            .floor(),
        scale,
    )
}

#[test]
fn navigation_rules_restore_editor_or_main() {
    for origin in [AppScreen::Editor, AppScreen::MainMenu] {
        let tuning = Tuning::default();
        let mut draft = Menu::new(tuning, Language::SimplifiedChinese);
        draft.open_developer(
            tuning,
            &WeaponProfiles::factory(),
            TargetSettings::default(),
        );
        draft.close();
        let mut pages = menu::MenuStack::default();
        if origin == AppScreen::Editor {
            pages.clear();
        }
        pages.push(MenuPage::Settings);
        let saved = RulesReturn {
            origin,
            pages,
            draft,
        };
        let mut stack = menu::MenuStack::default();
        let mut active = Menu::new(tuning, Language::SimplifiedChinese);
        let (screen, overlay) = saved.restore(&mut stack, &mut active);
        assert!(active.developer() && screen == origin);
        assert_eq!(overlay, origin == AppScreen::Editor);
        active.close();
        assert_eq!(stack.pop(), Some(MenuPage::Settings));
        assert_eq!(
            stack.top(),
            (origin == AppScreen::MainMenu).then_some(MenuPage::MainMenu)
        );
    }
}

#[test]
fn training_skin_and_career() {
    let p = crate::profile::Profile::factory();
    let mut g = Game::with_tuning(Map::Training, p.tuning, p.targets, p.weapons);
    let mut stats = CareerStats::default();
    assert!(record_visit(Map::Training, &mut stats));
    assert!(!record_visit(g.map, &mut stats));
    assert_eq!(stats.training_visits, 1);
    let (_,prev,next) = view::training_skin_picker_rects();
    assert!(view::facility::hit(g.drill().unwrap(),next.center(),false).is_none());
    let skin = skin_click(g.player_skin,next.center()).unwrap();
    assert_eq!(skin_click(skin,prev.center()),Some(g.player_skin));
    assert_ne!(skin,g.player_skin);
    apply_skin(&mut g,skin);
    assert_eq!(g.battle.as_ref().unwrap().skin_of(0),skin);
    g.teleport(1);
    g.battle.as_mut().unwrap().player_hit(1, 2500, crate::armor::DamageSource::Bullet);
    assert!(record_peak(&g,&mut stats));
    g.exercise_action(2);
    assert!(!record_peak(&g,&mut stats));
    assert_eq!(stats.best_training_dps,25.);
}

#[test]
fn parity_scope_leaves_screen_and_recenters() {
    let mut g = Game::with_tuning(
        Map::Training,
        Default::default(),
        Default::default(),
        Default::default(),
    );
    g.player.equip_fresh(WeaponKind::Carbine);
    g.player.carbine.settings.set(Field::Zoom, 4.);
    g.player.carbine.settings.set(Field::AimLook, 220.);
    g.player.carbine.aim.advance(5., true, false, 0.1);
    let focus = Vec2::splat(700.);
    let center = vec2(WIDTH, HEIGHT) * 0.5;
    for i in 0..24 {
        let d = Vec2::from_angle(i as f32 * std::f32::consts::PI / 12.);
        let mut camera = MapView::follow(g.map, focus);
        let cursor = center + d * (center / d.abs()).min_element();
        follow_player(&mut camera, &g, focus, true, cursor, 5.);
        assert!(
            (camera.world_at(center).distance(focus) - 220. * balance::combat_balance().ads_view)
                .abs()
                < 0.001
        );
        assert!(!Rect::new(0., 0., WIDTH, HEIGHT).contains(camera.screen_at(focus)));
        assert!((camera.world_at(cursor) - focus).normalize().distance(d) < 0.0001);
        follow_player(&mut camera, &g, focus, false, cursor, 5.);
        assert!(camera.world_at(center).distance(focus) < 0.001);
    }
}
