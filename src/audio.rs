use crate::carbine::CarbineSound;
use crate::game::SoundCue;
use crate::weapon::WeaponKind;
use macroquad::audio::{PlaySoundParams, Sound, load_sound_from_bytes, play_sound};
use macroquad::prelude::Vec2;

const MIN_AUDIBLE_VOLUME: f32 = 0.015;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiSfx {
    Hover,
    Click,
    Tab,
    Confirm,
    Cancel,
}

struct SoundBank {
    sounds: Vec<Sound>,
    next: usize,
}

impl SoundBank {
    fn new(sounds: impl Into<Vec<Sound>>) -> Self {
        Self {
            sounds: sounds.into(),
            next: 0,
        }
    }

    fn next(&mut self) -> &Sound {
        let sound = &self.sounds[self.next];
        self.next = (self.next + 1) % self.sounds.len();
        sound
    }
}

pub struct GameAudio {
    engine:Sound,
    impact:Sound,
    last_engine:f32,
    last_air_time:f32,
    step_index:[[usize;4];32],
    foley_seed:u32,
    spatial: Vec<Sound>,
    water_gate: WaterGate,
    pub volume: u8,
    pub master_volume: u8,
    pub sfx_volume: u8,
    pub muted: bool,
    catalog_shots: Vec<SoundBank>,
    catalog_suppressed: Vec<Sound>,
    pistol_release: Sound,
    pistol_seat: Sound,
    sniper_open: Sound,
    sniper_close: Sound,
    smg_release: Sound,
    smg_insert: Sound,
    smg_seat: Sound,
    mode_selector: Sound,
    shots: SoundBank,
    carbine_dry_fire: Sound,
    carbine_aim: Sound,
    shotgun_blast: Sound,
    shotgun_pump: Sound,
    shotgun_shell: Sound,
    suppressed_shots: SoundBank,
    suppressed_shotgun: Sound,
    reload_start: Sound,
    magazine_release: Sound,
    magazine_insert: Sound,
    magazine_seat: Sound,
    casing_impacts: SoundBank,
    magazine_impact: Sound,

    dagger_swings: SoundBank,
    spear_thrusts: SoundBank,
    spear_brace: Sound,
    spear_charge_start: Sound,
    spear_charge_full: Sound,
    spear_throw: Sound,
    spear_wall_hit: Sound,
    spear_drop: Sound,
    spear_pickup: Sound,

    hit_targets: SoundBank,
    hit_targets_moving: SoundBank,
    bullet_walls: SoundBank,
    hit_enemies: SoundBank,
    hit_heavy: Sound,
    enemy_deaths: SoundBank,

    step_walks: SoundBank,
    step_runs: SoundBank,
    jump: Sound,
    land: Sound,
    equip_melee: Sound,
    equip_gun: Sound,

    enemy_spawn: Sound,
    sentinel_windup: Sound,
    sentinel_fire: Sound,
    bolt_impact: Sound,
    player_hurt: Sound,
    wave_incoming: Sound,
    wave_clear: Sound,
    victory: Sound,
    defeat: Sound,
    ui_click: Sound,

    grenade_pin_pull: Sound,
    grenade_throw: Sound,
    grenade_bounce: Sound,
    frag_explode: Sound,
    smoke_deploy: Sound,
    fire_ignite: Sound,

    crossbow_fire: Sound,
    crossbow_draw: Sound,
    crossbow_latch: Sound,

    hit_confirm: Sound,
    kill_confirm: Sound,

    airlift_jump: Sound,
    chute_open: Sound,
    chute_land: Sound,

    last_casing: f32,
    last_bullet_wall: f32,
    last_sentinel_windup: f32,
    last_bolt_impact: f32,
    last_hit: f32,
    last_hit_confirm: f32,
    last_ui_hover: f32,
    last_equip: f32,
    last_grenade_bounce: f32,
    last_reload: f32,
    last_step: f32,
    last_rival_shot: f32,
}

impl GameAudio {
    pub async fn load() -> Self {
        let mut catalog_shots = Vec::new();
        let mut catalog_suppressed = Vec::new();
        for asset in &crate::weapon::FIREARMS {
            let mut samples = Vec::new();
            for bytes in asset.shots {
                samples.push(load(bytes).await);
            }
            let supp = suppress_wav(asset.shots[0], asset.group, asset.id);
            catalog_suppressed.push(load(&supp).await);
            catalog_shots.push(SoundBank::new(samples));
        }
        let volume=std::fs::read_to_string(crate::localization::settings_dir().join("volume.cfg")).ok()
            .and_then(|v|v.trim().parse::<u8>().ok()).unwrap_or(100).min(100);
        let [pin_wav, throw_wav, bounce_wav, frag_wav, smoke_wav, fire_wav] = synth_grenade_wavs();
        let [cb_fire_wav, cb_draw_wav, cb_latch_wav] = synth_crossbow_wavs();
        let supp_1 = suppress_wav(SHOT_1, "rifles", "carbine");
        let supp_2 = suppress_wav(SHOT_2, "rifles", "carbine");
        let supp_3 = suppress_wav(SHOT_3, "rifles", "carbine");
        let supp_sg = suppress_wav(SHOTGUN_BLAST, "shotguns", "shotgun");
        let [hit_confirm_wav, kill_confirm_wav] = synth_feedback_wavs();
        let [airlift_jump_wav, chute_open_wav, chute_land_wav] = synth_airlift_wavs();
        let (door, splash) = valley_foley();
        let glass = glass_wav();
        let radio=alarm_wav(2);
        let mut spatial = Vec::new();
        for src in [
            STEP_WALK_1,
            STEP_RUN_1,
            LAND,
            SHOT_1,
            MAGAZINE_INSERT,
            &frag_wav,
            &door,
            &splash,
            &glass,
            &include_bytes!("../assets/valley22/default_grass_footstep.1.wav")[..],
            &include_bytes!("../assets/valley22/default_grass_footstep.2.wav")[..],
            &include_bytes!("../assets/valley22/default_grass_footstep.3.wav")[..],
            &include_bytes!("../assets/valley22/default_hard_footstep.1.wav")[..],
            &include_bytes!("../assets/valley22/default_hard_footstep.2.wav")[..],
            &include_bytes!("../assets/valley22/default_hard_footstep.3.wav")[..],
            &include_bytes!("../assets/valley22/default_water_footstep.1.wav")[..],
            &include_bytes!("../assets/valley22/default_water_footstep.2.wav")[..],
            &include_bytes!("../assets/valley22/default_water_footstep.3.wav")[..],
            &include_bytes!("../assets/valley22/default_wood_footstep.1.wav")[..],
            &include_bytes!("../assets/valley22/default_wood_footstep.2.wav")[..],
            &include_bytes!("../assets/valley22/doors_door_open.wav")[..],
            &include_bytes!("../assets/valley22/doors_door_close.wav")[..],
            &include_bytes!("../assets/valley22/default_break_glass.1.wav")[..],
            &include_bytes!("../assets/valley22/default_tool_breaks.1.wav")[..],
            &include_bytes!("../assets/valley22/default_dig_snappy.wav")[..],&radio[..],

        ] {
            for i in -4..=4 {
                spatial.push(load(&pan_wav(src, i as f32 / 4.)).await);
            }
        }
        Self {
            engine:load(&air_wav(false)).await,impact:load(&air_wav(true)).await,
            last_engine:-1.,last_air_time:-1.,
            step_index:[[0;4];32],
            foley_seed:0x1381bc43,
            spatial,
            water_gate: WaterGate::default(),
            volume,
            master_volume: volume,
            sfx_volume: 100,
            muted: false,
            pistol_release: load(include_bytes!("../assets/audio/pistol_release.wav")).await,
            pistol_seat: load(include_bytes!("../assets/audio/pistol_seat.wav")).await,
            sniper_open: load(include_bytes!("../assets/audio/sniper_open.wav")).await,
            sniper_close: load(include_bytes!("../assets/audio/sniper_close.wav")).await,
            mode_selector: load(include_bytes!("../assets/audio/mode_selector.wav")).await,
            smg_release: load(include_bytes!("../assets/audio/smg_release.wav")).await,
            smg_insert: load(include_bytes!("../assets/audio/smg_insert.wav")).await,
            smg_seat: load(include_bytes!("../assets/audio/smg_seat.wav")).await,
            catalog_shots,
            catalog_suppressed,
            shots: SoundBank::new([
                load(SHOT_1).await,
                load(SHOT_2).await,
                load(SHOT_3).await,
                load(SHOT_4).await,
            ]),
            carbine_dry_fire: load(CARBINE_DRY_FIRE).await,
            carbine_aim: load(CARBINE_AIM).await,
            shotgun_blast: load(SHOTGUN_BLAST).await,
            shotgun_pump: load(SHOTGUN_PUMP).await,
            suppressed_shots: SoundBank::new([
                load(&supp_1).await,
                load(&supp_2).await,
                load(&supp_3).await,
            ]),
            suppressed_shotgun: load(&supp_sg).await,
            shotgun_shell: load(SHOTGUN_SHELL).await,
            reload_start: load(RELOAD_START).await,
            magazine_release: load(MAGAZINE_RELEASE).await,
            magazine_insert: load(MAGAZINE_INSERT).await,
            magazine_seat: load(MAGAZINE_SEAT).await,
            casing_impacts: SoundBank::new([
                load(CASING_IMPACT_1).await,
                load(CASING_IMPACT_2).await,
                load(CASING_IMPACT_3).await,
            ]),
            magazine_impact: load(MAGAZINE_IMPACT).await,

            dagger_swings: SoundBank::new([load(DAGGER_SWING_1).await, load(DAGGER_SWING_2).await]),
            spear_thrusts: SoundBank::new([load(SPEAR_THRUST_1).await, load(SPEAR_THRUST_2).await]),
            spear_brace: load(SPEAR_BRACE).await,
            spear_charge_start: load(SPEAR_CHARGE_START).await,
            spear_charge_full: load(SPEAR_CHARGE_FULL).await,
            spear_throw: load(SPEAR_THROW).await,
            spear_wall_hit: load(SPEAR_WALL_HIT).await,
            spear_drop: load(SPEAR_DROP).await,
            spear_pickup: load(SPEAR_PICKUP).await,

            hit_targets: SoundBank::new([load(HIT_TARGET_1).await, load(HIT_TARGET_2).await]),
            hit_targets_moving: SoundBank::new([
                load(HIT_TARGET_MOVING_1).await,
                load(HIT_TARGET_MOVING_2).await,
            ]),
            bullet_walls: SoundBank::new([load(BULLET_WALL_1).await, load(BULLET_WALL_2).await]),
            hit_enemies: SoundBank::new([load(HIT_ENEMY_1).await, load(HIT_ENEMY_2).await]),
            hit_heavy: load(HIT_HEAVY).await,
            enemy_deaths: SoundBank::new([load(ENEMY_DEATH_1).await, load(ENEMY_DEATH_2).await]),

            step_walks: SoundBank::new([
                load(STEP_WALK_1).await,
                load(STEP_WALK_2).await,
                load(STEP_WALK_3).await,
            ]),
            step_runs: SoundBank::new([
                load(STEP_RUN_1).await,
                load(STEP_RUN_2).await,
                load(STEP_RUN_3).await,
            ]),
            jump: load(JUMP).await,
            land: load(LAND).await,
            equip_melee: load(EQUIP_MELEE).await,
            equip_gun: load(EQUIP_GUN).await,

            enemy_spawn: load(ENEMY_SPAWN).await,
            sentinel_windup: load(SENTINEL_WINDUP).await,
            sentinel_fire: load(SENTINEL_FIRE).await,
            bolt_impact: load(BOLT_IMPACT).await,
            player_hurt: load(PLAYER_HURT).await,
            wave_incoming: load(WAVE_INCOMING).await,
            wave_clear: load(WAVE_CLEAR).await,
            victory: load(VICTORY).await,
            defeat: load(DEFEAT).await,
            ui_click: load(UI_CLICK).await,

            grenade_pin_pull: load(&pin_wav).await,
            grenade_throw: load(&throw_wav).await,
            grenade_bounce: load(&bounce_wav).await,
            frag_explode: load(&frag_wav).await,
            smoke_deploy: load(&smoke_wav).await,
            fire_ignite: load(&fire_wav).await,

            crossbow_fire: load(&cb_fire_wav).await,
            crossbow_draw: load(&cb_draw_wav).await,
            crossbow_latch: load(&cb_latch_wav).await,

            hit_confirm: load(&hit_confirm_wav).await,
            kill_confirm: load(&kill_confirm_wav).await,

            airlift_jump: load(&airlift_jump_wav).await,
            chute_open: load(&chute_open_wav).await,
            chute_land: load(&chute_land_wav).await,

            last_casing: -10.0,
            last_bullet_wall: -10.0,
            last_sentinel_windup: -10.0,
            last_bolt_impact: -10.0,
            last_hit: -10.0,
            last_hit_confirm: -10.0,
            last_ui_hover: -10.0,
            last_equip: -10.0,
            last_grenade_bounce: -10.0,
            last_reload: -10.0,
            last_step: -10.0,
            last_rival_shot: -10.0,
        }
    }

    pub fn effective_gain(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            (f32::from(self.master_volume) / 100.0) * (f32::from(self.sfx_volume) / 100.0)
        }
    }

    pub fn apply_settings(&mut self, master: u8, sfx: u8, muted: bool) {
        self.master_volume = master.min(100);
        self.sfx_volume = sfx.min(100);
        self.muted = muted;
        self.volume = if muted {
            0
        } else {
            ((u16::from(self.master_volume) * u16::from(self.sfx_volume)) / 100) as u8
        };
    }
    pub fn suppressed_shot(&self) {
        emit(&self.spatial[3 * 9 + 4], self.effective_gain() * 0.16);
    }

    pub fn play_carbine(
        &mut self,
        cue: CarbineSound,
        weapon: Option<WeaponKind>,
        listener: Vec2,
        now: f32,
    ) {
        self.carbine_at_gain(cue, weapon, listener, now, 1.);
    }
    pub fn play_rival(
        &mut self,
        cue: crate::editor::combat::WeaponCue,
        kind: WeaponKind,
        source: Vec2,
        listener: Vec2,
        now: f32,
    ) {
        use crate::editor::combat::WeaponCue;
        let gain = atten(source, listener, 340.);
        if gain * self.effective_gain() * 0.72 < MIN_AUDIBLE_VOLUME {
            return;
        }
        match cue {
            WeaponCue::Gun(CarbineSound::Shot | CarbineSound::SuppressedShot)
            | WeaponCue::Action(SoundCue::ShotgunBlast | SoundCue::SuppressedShotgunBlast)
                if !ready(&mut self.last_rival_shot, now, 0.028) => {}
            WeaponCue::Gun(c) => self.carbine_at_gain(c, Some(kind), listener, now, gain),
            WeaponCue::Action(c) => self.cue_at_gain(c, listener, now, gain),
        }
    }
    fn carbine_at_gain(
        &mut self,
        cue: CarbineSound,
        weapon: Option<WeaponKind>,
        listener: Vec2,
        now: f32,
        gain: f32,
    ) {
        let gain = gain * self.effective_gain();
        let emit = |sample: &Sound, volume: f32| emit(sample, volume * gain);
        let impact_gain =
            |pos: Vec2, speed: f32| (speed / 65.0).min(1.0) * atten(pos, listener, 190.0);
        let group = weapon
            .and_then(WeaponKind::asset_index)
            .map(|i| crate::weapon::FIREARMS[i].group);
        match (group, cue) {
            (Some("smgs"), CarbineSound::MagazineRelease) => return emit(&self.smg_release, 0.47),
            (Some("smgs"), CarbineSound::MagazineInsert) => return emit(&self.smg_insert, 0.42),
            (Some("smgs"), CarbineSound::MagazineSeat) => return emit(&self.smg_seat, 0.54),
            (Some("pistols"), CarbineSound::MagazineRelease) => {
                return emit(&self.pistol_release, 0.48);
            }
            (Some("pistols"), CarbineSound::MagazineSeat) => return emit(&self.pistol_seat, 0.5),
            (Some("pistols" | "snipers"), CarbineSound::MagazineInsert) => return,
            _ => {}
        }
        match cue {
            CarbineSound::Shot if weapon.and_then(WeaponKind::asset_index).is_some() => emit(
                self.catalog_shots[weapon.unwrap().asset_index().unwrap()].next(),
                0.66,
            ),
            CarbineSound::SuppressedShot if weapon.and_then(WeaponKind::asset_index).is_some() => {
                let vol = match group {
                    Some("pistols" | "smgs") => 0.39,
                    Some("snipers") => 0.50,
                    _ => 0.45,
                };
                emit(
                    &self.catalog_suppressed[weapon.unwrap().asset_index().unwrap()],
                    vol,
                )
            }
            CarbineSound::SuppressedShot => emit(self.suppressed_shots.next(), 0.44),
            CarbineSound::BoltOpen => emit(&self.sniper_open, 0.69),
            CarbineSound::BoltClose => emit(&self.sniper_close, 0.72),
            CarbineSound::Shot => emit(self.shots.next(), 0.66),
            CarbineSound::ReloadStart => {
                if ready(&mut self.last_reload, now, 0.06) {
                    emit(&self.reload_start, 0.44);
                }
            }
            CarbineSound::MagazineRelease => emit(&self.magazine_release, 0.46),
            CarbineSound::MagazineInsert => emit(&self.magazine_insert, 0.40),
            CarbineSound::MagazineSeat => emit(&self.magazine_seat, 0.54),
            CarbineSound::CasingImpact { pos, speed } => {
                let vol = 0.26 * impact_gain(pos, speed);
                if vol >= MIN_AUDIBLE_VOLUME && ready(&mut self.last_casing, now, 0.035) {
                    emit(self.casing_impacts.next(), vol);
                }
            }
            CarbineSound::MagazineImpact { pos, speed } => {
                emit(&self.magazine_impact, 0.26 * impact_gain(pos, speed));
            }
        }
    }

    pub fn play_cue(&mut self, cue: SoundCue, listener: Vec2, now: f32) {
        self.cue_at_gain(cue, listener, now, 1.);
    }
    fn cue_at_gain(&mut self, cue: SoundCue, listener: Vec2, now: f32, gain: f32) {
        let gain = gain * self.effective_gain();
        let emit = |sample: &Sound, volume: f32| emit(sample, volume * gain);
        match cue {
            SoundCue::Footstep { running } => {
                if ready(&mut self.last_step, now, 0.045) {
                    if running {
                        emit(self.step_runs.next(), 0.24);
                    } else {
                        emit(self.step_walks.next(), 0.17);
                    }
                }
            }
            SoundCue::ModeSelector => emit(&self.mode_selector, 0.48),
            SoundCue::Jump => {
                if ready(&mut self.last_step, now, 0.045) {
                    emit(&self.jump, 0.28);
                }
            }
            SoundCue::Land => {
                if ready(&mut self.last_step, now, 0.045) {
                    emit(&self.land, 0.34);
                }
            }
            SoundCue::Equip(kind) => {
                if ready(&mut self.last_equip, now, 0.08) {
                    let (sound, volume) = match kind {
                        WeaponKind::Pistol
                        | WeaponKind::Carbine
                        | WeaponKind::Rifle
                        | WeaponKind::Shotgun
                        | WeaponKind::Crossbow => (&self.equip_gun, 0.34),
                        k if k.magazine_fed() => (&self.equip_gun, 0.34),
                        _ => (&self.equip_melee, 0.28),
                    };
                    emit(sound, volume);
                }
            }
            SoundCue::DaggerSwing => emit(self.dagger_swings.next(), 0.40),
            SoundCue::SpearThrust => emit(self.spear_thrusts.next(), 0.45),
            SoundCue::SpearBrace => emit(&self.spear_brace, 0.38),
            SoundCue::SpearChargeStart => emit(&self.spear_charge_start, 0.34),
            SoundCue::SpearChargeFull => emit(&self.spear_charge_full, 0.40),
            SoundCue::SpearThrow { power } => emit(&self.spear_throw, 0.36 + 0.16 * power),
            SoundCue::SpearWallHit { pos } => {
                emit(&self.spear_wall_hit, 0.44 * atten(pos, listener, 320.0));
            }
            SoundCue::SpearDrop { pos } => {
                emit(&self.spear_drop, 0.36 * atten(pos, listener, 260.0));
            }
            SoundCue::SpearPickup => emit(&self.spear_pickup, 0.40),
            SoundCue::CarbineDryFire => emit(&self.carbine_dry_fire, 0.42),
            SoundCue::CarbineAim => emit(&self.carbine_aim, 0.18),
            SoundCue::ShotgunBlast => emit(&self.shotgun_blast, 0.64),
            SoundCue::SuppressedShotgunBlast => emit(&self.suppressed_shotgun, 0.47),
            SoundCue::ShotgunPump => emit(&self.shotgun_pump, 0.42),
            SoundCue::SniperRoundLoad => {
                if ready(&mut self.last_reload, now, 0.06) {
                    emit(&self.pistol_seat, 0.32);
                }
            }
            SoundCue::ShotgunShellLoad => {
                if ready(&mut self.last_reload, now, 0.06) {
                    emit(&self.shotgun_shell, 0.35);
                }
            }
            SoundCue::ShotgunDryFire => emit(&self.carbine_dry_fire, 0.42),
            SoundCue::CrossbowFire => emit(&self.crossbow_fire, 0.52),
            SoundCue::CrossbowDraw => emit(&self.crossbow_draw, 0.34),
            SoundCue::CrossbowLatch => emit(&self.crossbow_latch, 0.40),
            SoundCue::BulletWallHit { pos } => {
                let vol = 0.34 * atten(pos, listener, 340.0);
                if vol >= MIN_AUDIBLE_VOLUME && ready(&mut self.last_bullet_wall, now, 0.045) {
                    emit(self.bullet_walls.next(), vol);
                }
            }
            SoundCue::HitTrainingTarget { pos, moving, heavy } => {
                let base = if heavy { 0.50 } else { 0.44 };
                let vol = base * atten(pos, listener, 340.0);
                if vol >= MIN_AUDIBLE_VOLUME && ready(&mut self.last_hit, now, 0.030) {
                    let sound = if moving {
                        self.hit_targets_moving.next()
                    } else if heavy {
                        &self.hit_heavy
                    } else {
                        self.hit_targets.next()
                    };
                    emit(sound, vol);
                }
            }
            SoundCue::HitEnemy { pos, heavy } => {
                let base = if heavy { 0.52 } else { 0.44 };
                let vol = base * atten(pos, listener, 180.0);
                if vol >= MIN_AUDIBLE_VOLUME && ready(&mut self.last_hit, now, 0.030) {
                    let sound = if heavy {
                        &self.hit_heavy
                    } else {
                        self.hit_enemies.next()
                    };
                    emit(sound, vol);
                }
            }
            SoundCue::EnemyDeath { pos } => {
                emit(self.enemy_deaths.next(), 0.48 * atten(pos, listener, 180.0));
            }
            SoundCue::HitConfirm => {
                if ready(&mut self.last_hit_confirm, now, 0.032) {
                    emit(&self.hit_confirm, 0.52);
                }
            }
            SoundCue::KillConfirm => emit(&self.kill_confirm, 0.78),
            SoundCue::EnemySpawn => emit(&self.enemy_spawn, 0.44),
            SoundCue::SentinelWindup { pos } => {
                let vol = 0.32 * atten(pos, listener, 360.0);
                if vol >= MIN_AUDIBLE_VOLUME && ready(&mut self.last_sentinel_windup, now, 0.18) {
                    emit(&self.sentinel_windup, vol);
                }
            }
            SoundCue::SentinelFire { pos } => {
                emit(&self.sentinel_fire, 0.42 * atten(pos, listener, 360.0));
            }
            SoundCue::BoltImpact { pos } => {
                let vol = 0.32 * atten(pos, listener, 340.0);
                if vol >= MIN_AUDIBLE_VOLUME && ready(&mut self.last_bolt_impact, now, 0.045) {
                    emit(&self.bolt_impact, vol);
                }
            }
            SoundCue::PlayerHurt => emit(&self.player_hurt, 0.58),
            SoundCue::WaveIncoming => emit(&self.wave_incoming, 0.46),
            SoundCue::WaveClear => emit(&self.wave_clear, 0.50),
            SoundCue::Victory => emit(&self.victory, 0.54),
            SoundCue::Defeat => emit(&self.defeat, 0.54),
            SoundCue::GrenadePinPull => emit(&self.grenade_pin_pull, 0.44),
            SoundCue::GrenadeThrow => emit(&self.grenade_throw, 0.38),
            SoundCue::GrenadeBounce { pos } => {
                let vol = 0.34 * atten(pos, listener, 240.0);
                if vol >= MIN_AUDIBLE_VOLUME && ready(&mut self.last_grenade_bounce, now, 0.06) {
                    emit(&self.grenade_bounce, vol);
                }
            }
            SoundCue::FragExplode { pos } => {
                emit(&self.frag_explode, 0.85 * atten(pos, listener, 520.0));
            }
            SoundCue::SmokeDeploy { pos } => {
                emit(&self.smoke_deploy, 0.55 * atten(pos, listener, 360.0));
            }
            SoundCue::FireIgnite { pos } => {
                emit(&self.fire_ignite, 0.58 * atten(pos, listener, 360.0));
            }
        }
    }

    pub fn play_ui_sfx(&mut self, kind: UiSfx, now: f32) {
        let master = self.effective_gain();
        if master <= 0.0 {
            return;
        }
        match kind {
            UiSfx::Hover => {
                if ready(&mut self.last_ui_hover, now, 0.055) {
                    emit(&self.carbine_aim, 0.11 * master);
                }
            }
            UiSfx::Click => emit(&self.ui_click, 0.30 * master),
            UiSfx::Tab => emit(&self.mode_selector, 0.28 * master),
            UiSfx::Confirm => emit(&self.spear_pickup, 0.30 * master),
            UiSfx::Cancel => emit(&self.magazine_release, 0.24 * master),
        }
    }

    /// Play tactile procedural skydiving cues: 0 = cabin exit, 1 = canopy pop, 2 = touchdown.
    pub fn play_airlift_sfx(&self, stage: u8) {
        let master = self.effective_gain();
        if master <= 0.0 {
            return;
        }
        match stage {
            0 => emit(&self.airlift_jump, 0.42 * master),
            1 => emit(&self.chute_open, 0.52 * master),
            2 => emit(&self.chute_land, 0.44 * master),
            _ => {}
        }
    }
}

fn emit(sound: &Sound, volume: f32) {
    let volume = volume.min(0.88);
    if volume < MIN_AUDIBLE_VOLUME {
        return;
    }
    play_sound(
        sound,
        PlaySoundParams {
            looped: false,
            volume,
        },
    );
}

fn ready(last: &mut f32, now: f32, min_gap: f32) -> bool {
    if now < *last {
        *last = -10.0;
    }
    if now - *last >= min_gap {
        *last = now;
        true
    } else {
        false
    }
}

fn atten(pos: Vec2, listener: Vec2, max_range: f32) -> f32 {
    if max_range <= 0.0 {
        return 0.0;
    }
    (1.0 - pos.distance(listener) / max_range).clamp(0.0, 1.0)
}

async fn load(bytes: &[u8]) -> Sound {
    load_sound_from_bytes(bytes)
        .await
        .expect("embedded game audio")
}

fn alarm_wav(stage:usize)->Vec<u8> {
            let samples:Vec<_>=(0..stage*6100).map(|i| {
                let t=(i%6100) as f32/44100.;
                (t*std::f32::consts::TAU*(590.+stage as f32*175.+t*950.)).sin()
                    *(t*180.).min(1.)*(1.-t*9.).max(0.)*0.82
            }).collect();
    encode_mono_wav(&samples)
}

fn encode_mono_wav(samples: &[f32]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&44100u32.to_le_bytes());
    out.extend_from_slice(&(44100u32 * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let q = (s.clamp(-0.92, 0.92) * 32767.0).round() as i16;
        out.extend_from_slice(&q.to_le_bytes());
    }
    out
}

pub(crate) fn synth_grenade_wavs() -> [Vec<u8>; 6] {
    let sr = 44100.0f32;
    let make = |dur: f32, mut f: Box<dyn FnMut(f32, f32) -> f32>| {
        let n = (dur * sr) as usize;
        let mut seed = 0x9E37_79B9u32;
        let mut samples = Vec::with_capacity(n);
        for i in 0..n {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = ((seed >> 9) as f32 / (u32::MAX >> 9) as f32) * 2.0 - 1.0;
            let t = i as f32 / sr;
            samples.push(f(t, noise));
        }
        encode_mono_wav(&samples)
    };
    let tau = std::f32::consts::TAU;
    let pin_pull = make(
        0.16,
        Box::new(move |t, n| {
            let click = (-t * 75.0).exp() * (tau * 2650.0 * t).sin() * 0.42;
            let slide = if t > 0.03 {
                (-(t - 0.03) * 32.0).exp() * ((tau * 3400.0 * t).sin() * 0.28 + n * 0.16)
            } else {
                0.0
            };
            (click + slide).clamp(-0.85, 0.85)
        }),
    );
    let throw = make(
        0.13,
        Box::new(move |t, n| {
            let env = (t / 0.025).min(1.0) * (1.0 - t / 0.13).max(0.0).powi(2);
            (n * 0.45 + (tau * (240.0 + t * 900.0) * t).sin() * 0.30) * env
        }),
    );
    let bounce = make(
        0.10,
        Box::new(move |t, n| {
            let env = (-t * 42.0).exp();
            ((tau * 920.0 * t).sin() * 0.45 + (tau * 1480.0 * t).sin() * 0.30 + n * 0.15) * env
        }),
    );
    // Realistic layered frag blast: crisp supersonic shockwave crack + deep sub-bass concussive punch
    // + low-passed rolling explosion tail & scattered debris
    let mut frag_lp = 0.0f32;
    let mut frag_debris_lp = 0.0f32;
    let frag = make(
        0.95,
        Box::new(move |t, n| {
            let crack = (-t * 95.0).exp() * n * 0.85;
            let punch_f = 165.0 * (-t * 24.0).exp() + 29.0;
            let punch = (-t * 4.6).exp() * (tau * punch_f * t).sin() * 0.72;
            let sub = (-t * 3.1).exp() * (tau * (52.0 - t * 18.0).max(24.0) * t).sin() * 0.42;
            frag_lp += 0.045 * (n - frag_lp);
            let rumble_env = (t / 0.012).min(1.0) * (-t * 2.7).exp();
            let rumble = frag_lp * 1.9 * rumble_env;
            let burst_gate = ((t * 31.0).sin() * (t * 17.0).cos()).abs();
            frag_debris_lp += 0.25 * (n - frag_debris_lp);
            let debris = if t > 0.04 {
                frag_debris_lp * (-(t - 0.04) * 3.8).exp() * burst_gate * 0.36
            } else {
                0.0
            };
            ((crack + punch + sub + rumble + debris) * 0.92).tanh() * 0.88
        }),
    );
    let smoke = make(
        0.50,
        Box::new(move |t, n| {
            let pop = (-t * 48.0).exp() * (tau * 180.0 * t).sin() * 0.45;
            let hiss_env = (t / 0.03).min(1.0) * (1.0 - t / 0.50).max(0.0).powf(0.8);
            (pop + n * 0.42 * hiss_env).clamp(-0.85, 0.85)
        }),
    );
    // Realistic Molotov incendiary: sharp glass bottle shatter -> explosive fuel flashover "FOOMP!" -> crackling fire tail
    let mut fire_roar_lp = 0.0f32;
    let mut fire_hp_prev = 0.0f32;
    let fire = make(
        0.92,
        Box::new(move |t, n| {
            let n_hp = n - fire_hp_prev * 0.85;
            fire_hp_prev = n;

            // 1. Glass bottle impact + multi-shard crystal tinkle (0..130ms)
            let shatter_burst = (-t * 48.0).exp() * n_hp * 0.65;
            let shard_1 = (-t * 28.0).exp()
                * ((tau * 3180.0 * t).sin() * 0.24
                    + (tau * 4620.0 * t).sin() * 0.20
                    + (tau * 6840.0 * t).sin() * 0.14);
            let t2 = (t - 0.022).max(0.0);
            let shard_2 = if t >= 0.022 {
                (-t2 * 26.0).exp()
                    * ((tau * 3740.0 * t2).sin() * 0.20
                        + (tau * 5390.0 * t2).sin() * 0.16
                        + n_hp * 0.18)
            } else {
                0.0
            };
            let t3 = (t - 0.052).max(0.0);
            let shard_3 = if t >= 0.052 {
                (-t3 * 30.0).exp() * (tau * 6120.0 * t3).sin() * 0.14
            } else {
                0.0
            };

            // 2. Fuel ignition "FOOMP" flashover swell (15..420ms)
            let tf = (t - 0.015).max(0.0);
            let foomp_env = if t >= 0.015 {
                (tf / 0.032).min(1.0) * (-tf * 4.4).exp()
            } else {
                0.0
            };
            let foomp_tone = (tau * (108.0 * (-tf * 6.0).exp() + 48.0) * tf).sin() * 0.42 * foomp_env;
            fire_roar_lp += 0.065 * (n - fire_roar_lp);
            let flare_roar = fire_roar_lp * 1.45 * ((t / 0.045).min(1.0) * (-t * 2.6).exp());

            // 3. Ongoing oil/flame crackle tail (60..920ms)
            let pop = ((t * 53.0).sin() * (t * 89.0 + 1.1).cos() > 0.72) as i32 as f32;
            let crackle = if t > 0.06 {
                (n_hp * 0.28 * pop + fire_roar_lp * 0.55) * (-(t - 0.06) * 2.1).exp()
            } else {
                0.0
            };

            let mix = shatter_burst + shard_1 + shard_2 + shard_3 + foomp_tone + flare_roar + crackle;
            (mix * 0.92).tanh() * 0.88
        }),
    );
    [pin_pull, throw, bounce, frag, smoke, fire]
}

pub(crate) fn synth_crossbow_wavs() -> [Vec<u8>; 3] {
    let sr = 44100.0f32;
    let make = |dur: f32, mut f: Box<dyn FnMut(f32, f32) -> f32>| {
        let n = (dur * sr) as usize;
        let mut seed = 0x517C_C1B7u32;
        let mut samples = Vec::with_capacity(n);
        for i in 0..n {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = ((seed >> 9) as f32 / (u32::MAX >> 9) as f32) * 2.0 - 1.0;
            let t = i as f32 / sr;
            samples.push(f(t, noise));
        }
        encode_mono_wav(&samples)
    };
    let tau = std::f32::consts::TAU;
    // Crisp sear release + taut bowstring twang + rail air whip
    let cb_fire = make(
        0.26,
        Box::new(move |t, n| {
            let sear = (-t * 140.0).exp() * ((tau * 2200.0 * t).sin() + n * 0.4) * 0.35;
            let twang_f = 225.0 - 80.0 * (1.0 - (-t * 18.0).exp());
            let string = (-t * 13.5).exp()
                * ((tau * twang_f * t).sin() * 0.48 + (tau * twang_f * 2.04 * t).sin() * 0.20);
            let air = (-t * 22.0).exp() * n * 0.24;
            (sear + string + air).tanh() * 0.85
        }),
    );
    // Ratcheting string draw along flight rail
    let cb_draw = make(
        0.24,
        Box::new(move |t, n| {
            let clicks = ((t * 28.0).fract() < 0.22) as i32 as f32;
            let env = (t / 0.02).min(1.0) * (1.0 - t / 0.24).max(0.0);
            let tick = clicks * (tau * 980.0 * t).sin() * 0.28;
            let pull = n * 0.16 + (tau * (160.0 + t * 240.0) * t).sin() * 0.22;
            (tick + pull) * env
        }),
    );
    // Crisp bolt lock & string latch click
    let cb_latch = make(
        0.10,
        Box::new(move |t, n| {
            let snap = (-t * 68.0).exp() * ((tau * 1580.0 * t).sin() * 0.45 + n * 0.20);
            let seat = (-(t - 0.015).max(0.0) * 42.0).exp() * (tau * 320.0 * t).sin() * 0.35;
            (snap + seat).clamp(-0.85, 0.85)
        }),
    );
    [cb_fire, cb_draw, cb_latch]
}

pub(crate) fn synth_feedback_wavs() -> [Vec<u8>; 2] {
    let sr = 44100.0f32;
    let make = |dur: f32, mut f: Box<dyn FnMut(f32, f32) -> f32>| {
        let n = (dur * sr) as usize;
        let mut seed = 0x9E37_79B9u32;
        let mut samples = Vec::with_capacity(n);
        for i in 0..n {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = ((seed >> 9) as f32 / (u32::MAX >> 9) as f32) * 2.0 - 1.0;
            let t = i as f32 / sr;
            samples.push(f(t, noise));
        }
        encode_mono_wav(&samples)
    };
    let tau = std::f32::consts::TAU;
    // Crisp FPS hitmarker tick: punchy high-mid click + short tight transient thump
    let hit_confirm = make(
        0.06,
        Box::new(move |t, n| {
            let env = (t / 0.001).min(1.0);
            let click_freq = 1300.0 + 900.0 * (-t * 140.0).exp();
            let click = (-t * 115.0).exp() * (tau * click_freq * t).sin() * 0.56;
            let body_freq = 210.0 + 210.0 * (-t * 90.0).exp();
            let body = (-t * 75.0).exp() * (tau * body_freq * t).sin() * 0.46;
            let snap = (-t * 160.0).exp() * n * 0.28;
            ((click + body + snap) * env).tanh() * 0.86
        }),
    );
    // Instant, bright crystalline Battlefield-style "叮" bell chime + trimmed high-passed strike transient
    let seat = decode_wav_mono(MAGAZINE_SEAT);
    let pk = seat
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.abs().total_cmp(&b.abs()))
        .map_or(0, |(i, _)| i);
    let trim_start = pk.saturating_sub((0.003 * sr) as usize);
    let strike_len = ((0.025 * sr) as usize).min(seat.len().saturating_sub(trim_start));
    let mut prev_s = trim_start
        .checked_sub(1)
        .and_then(|i| seat.get(i).copied())
        .unwrap_or(0.0);

    let len = (0.65 * sr) as usize;
    let fade_samples = (0.040 * sr) as usize;
    let mut buf = vec![0.0f32; len];
    for (i, sample) in buf.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let attack = (t / 0.0012).min(1.0);
        let bell = (-t * 5.0).exp()
            * ((tau * 2637.0 * t).sin() + (tau * 2642.5 * t).sin() * 0.72)
            * 0.46
            + (-t * 7.2).exp() * (tau * 3951.0 * t).sin() * 0.28
            + (-t * 10.5).exp() * (tau * 5296.0 * t).sin() * 0.22
            + (-t * 19.0).exp() * (tau * 7268.0 * t).sin() * 0.14
            + (-t * 11.0).exp() * (tau * 3155.0 * t).sin() * 0.10;
        let shimmer = if t >= 0.018 {
            let dt2 = t - 0.018;
            (-dt2 * 9.5).exp()
                * ((tau * 3136.0 * dt2).sin() + (tau * 6295.0 * dt2).sin() * 0.45)
                * 0.18
        } else {
            0.0
        };
        let strike = if i < strike_len {
            let s = seat[trim_start + i];
            let hp = s - prev_s;
            prev_s = s;
            let win = 1.0 - (i as f32 / strike_len as f32);
            hp * win * 0.45
        } else {
            0.0
        };
        let mut out = (bell + shimmer) * attack + strike;
        if i + fade_samples > len {
            out *= (len - i) as f32 / fade_samples as f32;
        }
        *sample = out;
    }
    let peak = buf.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
    if peak > 1e-4 {
        let norm = 0.88 / peak;
        for sample in &mut buf {
            *sample *= norm;
        }
    }
    let kill_confirm = encode_mono_wav(&buf);
    [hit_confirm, kill_confirm]
}

/// 44.1 kHz procedural skydiving cues:
/// 0 = cabin ramp leap whoosh, 1 = 2-stage pilot-chute snatch + nylon canopy bloom, 2 = soft landing cushion.
pub(crate) fn synth_airlift_wavs() -> [Vec<u8>; 3] {
    let sr = 44100.0f32;
    let tau = std::f32::consts::TAU;
    let make = |dur: f32, mut f: Box<dyn FnMut(f32, f32) -> f32>| {
        let n = (dur * sr) as usize;
        let mut seed = 0x51A7_9E37u32;
        let mut samples = Vec::with_capacity(n);
        for i in 0..n {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = ((seed >> 9) as f32 / (u32::MAX >> 9) as f32) * 2.0 - 1.0;
            samples.push(f(i as f32 / sr, noise));
        }
        encode_mono_wav(&samples)
    };

    // 0: Cabin exit wind-whoosh (rising air rush + subtle fabric snap)
    let mut lp0 = 0.0f32;
    let mut hp0 = 0.0f32;
    let jump = make(
        0.44,
        Box::new(move |t, n| {
            let cutoff = 280.0 + 780.0 * (t * 5.2).min(1.0) * (-t * 2.8).exp();
            let alpha = (tau * cutoff / sr).clamp(0.01, 0.35);
            lp0 += (n - lp0) * alpha;
            hp0 += (lp0 - hp0) * 0.018;
            let band = lp0 - hp0;
            let env = (t / 0.05).min(1.0) * (-((t - 0.07).max(0.0)) * 5.8).exp();
            let snap = (t * 145.0 * tau).sin() * (-t * 26.0).exp() * 0.18;
            (band * env * 1.45 + snap).clamp(-0.85, 0.85)
        }),
    );

    // 1: Two-beat parachute deployment: pilot-chute zip-snatch (0..0.15s) -> deep nylon canopy billow-whoomp (0.15..0.58s)
    let mut lp1 = 0.0f32;
    let mut lp1_low = 0.0f32;
    let open = make(
        0.60,
        Box::new(move |t, n| {
            lp1 += (n - lp1) * 0.14;
            lp1_low += (n - lp1_low) * 0.028;
            let zip = (lp1 - lp1_low) * (t / 0.02).min(1.0) * (-t * 14.0).exp() * 0.95;
            let u = (t - 0.15).max(0.0);
            let bloom_gate = if t >= 0.15 { 1.0 } else { 0.0 };
            let thump_f = 92.0 * (-u * 7.5).exp() + 38.0;
            let thump = (u * thump_f * tau).sin() * (u / 0.012).min(1.0) * (-u * 10.5).exp() * 0.58;
            let silk = lp1_low * (u / 0.025).min(1.0) * (-u * 6.2).exp() * 1.9;
            ((zip + bloom_gate * (thump + silk)) * 0.88).clamp(-0.88, 0.88)
        }),
    );

    // 2: Soft touchdown boot cushion + settling silk rustle
    let mut lp2 = 0.0f32;
    let land = make(
        0.28,
        Box::new(move |t, n| {
            lp2 += (n - lp2) * 0.08;
            let thud = (t * (105.0 * (-t * 18.0).exp() + 45.0) * tau).sin()
                * (t / 0.006).min(1.0)
                * (-t * 22.0).exp()
                * 0.55;
            let rustle = lp2 * (t / 0.02).min(1.0) * (-t * 11.5).exp() * 0.95;
            (thud + rustle).clamp(-0.85, 0.85)
        }),
    );

    [jump, open, land]
}

fn suppress_wav(raw: &[u8], group: &str, id: &str) -> Vec<u8> {
    let src = decode_wav_mono(raw);
    let sr = 44100.0f32;
    let tau = std::f32::consts::TAU;

    // 4-layer caliber-tuned tactical suppressor DSP (44.1 kHz):
    //   1. Shaped source core (preserves each weapon's native timbre while stripping harsh blast)
    //   2. Damped pneumatic chamber thump (tight sub-bass punch)
    //   3. Pressurized baffle gas release (crisp dry "pff/tss" air vent, NOT muddy underwater LPF)
    //   4. Crisp mechanical bolt/slide action click (+ subtle carrier return for auto/semi guns)
    let is_762 = matches!(id, "akm" | "groza" | "slr" | "mk14");
    let (dur, lp_a, body_decay, f0, f1, thump_decay, thump_amt, gas_decay, gas_amt, auto_bolt, tube_hz): (
        f32, f32, f32, f32, f32, f32, f32, f32, f32, bool, f32,
    ) = match group {
        "pistols" | "smgs" => (0.120, 0.16, 32.0, 260.0, 92.0, 42.0, 0.38, 36.0, 0.56, true, 0.0),
        "shotguns" => (0.190, 0.10, 17.0, 134.0, 44.0, 21.0, 0.64, 22.0, 0.52, id == "s12k", 410.0),
        "snipers" => (0.215, 0.11, 16.0, 158.0, 48.0, 19.0, 0.62, 19.0, 0.58, false, 560.0),
        _ if is_762 => (0.160, 0.13, 21.0, 184.0, 62.0, 27.0, 0.54, 26.0, 0.56, true, 480.0),
        _ => (0.140, 0.145, 25.0, 220.0, 76.0, 32.0, 0.46, 30.0, 0.58, true, 520.0),
    };

    // Deterministic per-weapon seed so each firearm has a distinct baffle hiss signature.
    let mut rng: u32 = 0x9e37_79b9;
    for b in group.bytes().chain(id.bytes()) {
        rng = rng.wrapping_mul(1664525).wrapping_add(u32::from(b) + 1013904223);
    }
    let len = (sr * dur) as usize;
    let mut out = vec![0.0f32; len];

    // Filter states for source core, gas band-pass, and mechanical click band-pass.
    let mut src_hp = 0.0f32;
    let mut src_prev = 0.0f32;
    let mut lp1 = 0.0f32;
    let mut lp2 = 0.0f32;
    let mut gas_hp = 0.0f32;
    let mut gas_prev = 0.0f32;
    let mut gas_lp1 = 0.0f32;
    let mut gas_lp2 = 0.0f32;
    let mut clk_hp = 0.0f32;
    let mut clk_prev = 0.0f32;
    let mut clk_lp = 0.0f32;
    let mut thump_phase = 0.0f32;
    let mut tube_phase = 0.0f32;
    let mut mech_phase = 0.0f32;

    for i in 0..len {
        let t = i as f32 / sr;
        let x = src.get(i).copied().unwrap_or(0.0);

        // Layer 1: High-pass DC rumble (<55 Hz) + two-pole low-pass on the real firearm sample
        src_hp = 0.992 * (src_hp + x - src_prev);
        src_prev = x;
        lp1 += lp_a * (src_hp - lp1);
        lp2 += (lp_a * 0.88) * (lp1 - lp2);
        let body = lp2 * (-t * body_decay).exp() * 0.78;

        // Layer 2: Tight pneumatic chamber thump with rapid pitch drop
        let freq = f1 + (f0 - f1) * (-t * 58.0).exp();
        thump_phase += tau * freq / sr;
        let thump_env = (t / 0.0014).min(1.0) * (-t * thump_decay).exp();
        let thump = thump_phase.sin() * thump_env * thump_amt;

        // Optional hollow metallic suppressor-tube resonance (snipers / 7.62 / rifles)
        let tube = if tube_hz > 0.0 {
            tube_phase += tau * tube_hz / sr;
            tube_phase.sin() * (t / 0.0010).min(1.0) * (-t * 52.0).exp() * 0.14
        } else {
            0.0
        };

        // White noise source for baffle gas vent & bolt action click
        rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
        let white = ((rng >> 9) as f32 / (1u32 << 23) as f32) * 2.0 - 1.0;

        // Layer 3: Dry baffled gas release (~1.2–4.0 kHz sculpted air-whoosh)
        gas_hp = 0.84 * (gas_hp + white - gas_prev);
        gas_prev = white;
        gas_lp1 += 0.34 * (gas_hp - gas_lp1);
        gas_lp2 += 0.28 * (gas_lp1 - gas_lp2);
        let gas_attack = (t / 0.0038).min(1.0);
        let gas = gas_lp2 * gas_attack * (-t * gas_decay).exp() * gas_amt * 1.45;

        // Layer 4: Crisp tactile mechanical bolt / slide clack (onset + subtle carrier return)
        clk_hp = 0.72 * (clk_hp + white - clk_prev);
        clk_prev = white;
        clk_lp += 0.52 * (clk_hp - clk_lp);
        mech_phase += tau * 3150.0 / sr;
        let clack_a = if t < 0.012 {
            (clk_lp * 0.75 + mech_phase.sin() * 0.25) * (-t * 320.0).exp() * 0.42
        } else {
            0.0
        };
        let clack_b = if auto_bolt && (0.026..0.042).contains(&t) {
            let dt_b = t - 0.026;
            (clk_lp * 0.70 + mech_phase.sin() * 0.30) * (-dt_b * 340.0).exp() * 0.22
        } else {
            0.0
        };

        let env = (t / 0.0008).min(1.0) * (((len - 1 - i) as f32) / 550.0).min(1.0);
        // Gentle soft-clipping saturator keeps transient crisp and warm
        let mixed = (body + thump + tube + gas + clack_a + clack_b) * env;
        out[i] = (mixed * 1.35).tanh();
    }

    let peak = out.iter().fold(0.0f32, |m, &v| m.max(v.abs())).max(1e-4);
    let scale = 0.84 / peak;
    for v in &mut out {
        *v = (*v * scale).clamp(-1.0, 1.0);
    }
    encode_mono_wav(&out)
}

fn decode_wav_mono(bytes: &[u8]) -> Vec<f32> {
    let mut offset = 12usize;
    let mut channels = 1usize;
    let mut data_slice: &[u8] = &[];
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
        let payload_start = offset + 8;
        let payload_end = (payload_start + size).min(bytes.len());
        let payload = &bytes[payload_start..payload_end];
        if id == b"fmt " && payload.len() >= 4 {
            channels = u16::from_le_bytes([payload[2], payload[3]]).max(1) as usize;
        } else if id == b"data" {
            data_slice = payload;
        }
        offset = payload_end + (size & 1);
    }
    let frame_bytes = channels * 2;
    let frames = data_slice.len() / frame_bytes;
    let mut out = Vec::with_capacity(frames);
    for f in 0..frames {
        let mut acc = 0.0f32;
        for c in 0..channels {
            let p = f * frame_bytes + c * 2;
            acc += f32::from(i16::from_le_bytes([data_slice[p], data_slice[p + 1]])) / 32768.0;
        }
        out.push(acc / channels as f32);
    }
    out
}

const SHOT_1: &[u8] = include_bytes!("../assets/audio/shot_1.wav");
const SHOT_2: &[u8] = include_bytes!("../assets/audio/shot_2.wav");
const SHOT_3: &[u8] = include_bytes!("../assets/audio/shot_3.wav");
const SHOT_4: &[u8] = include_bytes!("../assets/audio/shot_4.wav");
const CARBINE_DRY_FIRE: &[u8] = include_bytes!("../assets/audio/carbine_dry_fire.wav");
const CARBINE_AIM: &[u8] = include_bytes!("../assets/audio/carbine_aim.wav");
const SHOTGUN_BLAST: &[u8] = include_bytes!("../assets/audio/shotgun_blast.wav");
const SHOTGUN_PUMP: &[u8] = include_bytes!("../assets/audio/shotgun_pump.wav");
const SHOTGUN_SHELL: &[u8] = include_bytes!("../assets/audio/shotgun_shell.wav");
const RELOAD_START: &[u8] = include_bytes!("../assets/audio/reload_start.wav");
const MAGAZINE_RELEASE: &[u8] = include_bytes!("../assets/audio/magazine_release.wav");
const MAGAZINE_INSERT: &[u8] = include_bytes!("../assets/audio/magazine_insert.wav");
const MAGAZINE_SEAT: &[u8] = include_bytes!("../assets/audio/magazine_seat.wav");
const CASING_IMPACT_1: &[u8] = include_bytes!("../assets/audio/casing_impact_1.wav");
const CASING_IMPACT_2: &[u8] = include_bytes!("../assets/audio/casing_impact_2.wav");
const CASING_IMPACT_3: &[u8] = include_bytes!("../assets/audio/casing_impact_3.wav");
const MAGAZINE_IMPACT: &[u8] = include_bytes!("../assets/audio/magazine_impact.wav");

const DAGGER_SWING_1: &[u8] = include_bytes!("../assets/audio/dagger_swing_1.wav");
const DAGGER_SWING_2: &[u8] = include_bytes!("../assets/audio/dagger_swing_2.wav");
const SPEAR_THRUST_1: &[u8] = include_bytes!("../assets/audio/spear_thrust_1.wav");
const SPEAR_THRUST_2: &[u8] = include_bytes!("../assets/audio/spear_thrust_2.wav");
const SPEAR_BRACE: &[u8] = include_bytes!("../assets/audio/spear_brace.wav");
const SPEAR_CHARGE_START: &[u8] = include_bytes!("../assets/audio/spear_charge_start.wav");
const SPEAR_CHARGE_FULL: &[u8] = include_bytes!("../assets/audio/spear_charge_full.wav");
const SPEAR_THROW: &[u8] = include_bytes!("../assets/audio/spear_throw.wav");
const SPEAR_WALL_HIT: &[u8] = include_bytes!("../assets/audio/spear_wall_hit.wav");
const SPEAR_DROP: &[u8] = include_bytes!("../assets/audio/spear_drop.wav");
const SPEAR_PICKUP: &[u8] = include_bytes!("../assets/audio/spear_pickup.wav");

const HIT_TARGET_1: &[u8] = include_bytes!("../assets/audio/hit_target_1.wav");
const HIT_TARGET_2: &[u8] = include_bytes!("../assets/audio/hit_target_2.wav");
const HIT_TARGET_MOVING_1: &[u8] = include_bytes!("../assets/audio/hit_target_moving_1.wav");
const HIT_TARGET_MOVING_2: &[u8] = include_bytes!("../assets/audio/hit_target_moving_2.wav");
const BULLET_WALL_1: &[u8] = include_bytes!("../assets/audio/bullet_wall_1.wav");
const BULLET_WALL_2: &[u8] = include_bytes!("../assets/audio/bullet_wall_2.wav");
const HIT_ENEMY_1: &[u8] = include_bytes!("../assets/audio/hit_enemy_1.wav");
const HIT_ENEMY_2: &[u8] = include_bytes!("../assets/audio/hit_enemy_2.wav");
const HIT_HEAVY: &[u8] = include_bytes!("../assets/audio/hit_heavy.wav");
const ENEMY_DEATH_1: &[u8] = include_bytes!("../assets/audio/enemy_death_1.wav");
const ENEMY_DEATH_2: &[u8] = include_bytes!("../assets/audio/enemy_death_2.wav");

const STEP_WALK_1: &[u8] = include_bytes!("../assets/audio/step_walk_1.wav");
const STEP_WALK_2: &[u8] = include_bytes!("../assets/audio/step_walk_2.wav");
const STEP_WALK_3: &[u8] = include_bytes!("../assets/audio/step_walk_3.wav");
const STEP_RUN_1: &[u8] = include_bytes!("../assets/audio/step_run_1.wav");
const STEP_RUN_2: &[u8] = include_bytes!("../assets/audio/step_run_2.wav");
const STEP_RUN_3: &[u8] = include_bytes!("../assets/audio/step_run_3.wav");
const JUMP: &[u8] = include_bytes!("../assets/audio/jump.wav");
const LAND: &[u8] = include_bytes!("../assets/audio/land.wav");
const EQUIP_MELEE: &[u8] = include_bytes!("../assets/audio/equip_melee.wav");
const EQUIP_GUN: &[u8] = include_bytes!("../assets/audio/equip_gun.wav");

const ENEMY_SPAWN: &[u8] = include_bytes!("../assets/audio/enemy_spawn.wav");
const SENTINEL_WINDUP: &[u8] = include_bytes!("../assets/audio/sentinel_windup.wav");
const SENTINEL_FIRE: &[u8] = include_bytes!("../assets/audio/sentinel_fire.wav");
const BOLT_IMPACT: &[u8] = include_bytes!("../assets/audio/bolt_impact.wav");
const PLAYER_HURT: &[u8] = include_bytes!("../assets/audio/player_hurt.wav");
const WAVE_INCOMING: &[u8] = include_bytes!("../assets/audio/wave_incoming.wav");
const WAVE_CLEAR: &[u8] = include_bytes!("../assets/audio/wave_clear.wav");
const VICTORY: &[u8] = include_bytes!("../assets/audio/victory.wav");
const DEFEAT: &[u8] = include_bytes!("../assets/audio/defeat.wav");
const UI_CLICK: &[u8] = include_bytes!("../assets/audio/ui_click.wav");

#[cfg(test)]
mod tests {
    use super::*;

    const EMBEDDED_WAVS: &[(&str, &[u8])] = &[
        ("shot_1.wav", SHOT_1),
        ("shot_2.wav", SHOT_2),
        ("shot_3.wav", SHOT_3),
        ("shot_4.wav", SHOT_4),
        ("carbine_dry_fire.wav", CARBINE_DRY_FIRE),
        ("carbine_aim.wav", CARBINE_AIM),
        ("shotgun_blast.wav", SHOTGUN_BLAST),
        ("shotgun_pump.wav", SHOTGUN_PUMP),
        ("shotgun_shell.wav", SHOTGUN_SHELL),
        ("reload_start.wav", RELOAD_START),
        ("magazine_release.wav", MAGAZINE_RELEASE),
        ("magazine_insert.wav", MAGAZINE_INSERT),
        ("magazine_seat.wav", MAGAZINE_SEAT),
        ("casing_impact_1.wav", CASING_IMPACT_1),
        ("casing_impact_2.wav", CASING_IMPACT_2),
        ("casing_impact_3.wav", CASING_IMPACT_3),
        ("magazine_impact.wav", MAGAZINE_IMPACT),
        ("dagger_swing_1.wav", DAGGER_SWING_1),
        ("dagger_swing_2.wav", DAGGER_SWING_2),
        ("spear_thrust_1.wav", SPEAR_THRUST_1),
        ("spear_thrust_2.wav", SPEAR_THRUST_2),
        ("spear_brace.wav", SPEAR_BRACE),
        ("spear_charge_start.wav", SPEAR_CHARGE_START),
        ("spear_charge_full.wav", SPEAR_CHARGE_FULL),
        ("spear_throw.wav", SPEAR_THROW),
        ("spear_wall_hit.wav", SPEAR_WALL_HIT),
        ("spear_drop.wav", SPEAR_DROP),
        ("spear_pickup.wav", SPEAR_PICKUP),
        ("hit_target_1.wav", HIT_TARGET_1),
        ("hit_target_2.wav", HIT_TARGET_2),
        ("hit_target_moving_1.wav", HIT_TARGET_MOVING_1),
        ("hit_target_moving_2.wav", HIT_TARGET_MOVING_2),
        ("bullet_wall_1.wav", BULLET_WALL_1),
        ("bullet_wall_2.wav", BULLET_WALL_2),
        ("hit_enemy_1.wav", HIT_ENEMY_1),
        ("hit_enemy_2.wav", HIT_ENEMY_2),
        ("hit_heavy.wav", HIT_HEAVY),
        ("enemy_death_1.wav", ENEMY_DEATH_1),
        ("enemy_death_2.wav", ENEMY_DEATH_2),
        ("step_walk_1.wav", STEP_WALK_1),
        ("step_walk_2.wav", STEP_WALK_2),
        ("step_walk_3.wav", STEP_WALK_3),
        ("step_run_1.wav", STEP_RUN_1),
        ("step_run_2.wav", STEP_RUN_2),
        ("step_run_3.wav", STEP_RUN_3),
        ("jump.wav", JUMP),
        ("land.wav", LAND),
        ("equip_melee.wav", EQUIP_MELEE),
        ("equip_gun.wav", EQUIP_GUN),
        ("enemy_spawn.wav", ENEMY_SPAWN),
        ("sentinel_windup.wav", SENTINEL_WINDUP),
        ("sentinel_fire.wav", SENTINEL_FIRE),
        ("bolt_impact.wav", BOLT_IMPACT),
        ("player_hurt.wav", PLAYER_HURT),
        ("wave_incoming.wav", WAVE_INCOMING),
        ("wave_clear.wav", WAVE_CLEAR),
        ("victory.wav", VICTORY),
        ("defeat.wav", DEFEAT),
        ("ui_click.wav", UI_CLICK),
    ];

    #[test]
    fn all_firearms_have_valid_unique_pcm_and_suppressed_wavs() {
        let mut seen = std::collections::HashSet::new();
        for asset in &crate::weapon::FIREARMS {
            assert!(!asset.shots.is_empty(), "{} missing shots", asset.id);
            for (idx, bytes) in asset.shots.iter().enumerate() {
                assert_valid_pcm_wav(&format!("{}/{}-{idx}", asset.group, asset.id), bytes);
            }
            if asset.id != "frost" {
                assert!(
                    seen.insert(asset.shots[0]),
                    "duplicate gunshot wav for {}/{}",
                    asset.group,
                    asset.id
                );
            }
            let supp = super::suppress_wav(asset.shots[0], asset.group, asset.id);
            assert_valid_pcm_wav(&format!("supp-{}/{}", asset.group, asset.id), &supp);
        }
        assert!(seen.insert(SHOT_1), "carbine shares gunshot wav");
        assert!(seen.insert(SHOTGUN_BLAST), "shotgun shares gunshot wav");
        for (tag, wav) in [
            ("supp-carbine", super::suppress_wav(SHOT_1, "rifles", "carbine")),
            ("supp-shotgun", super::suppress_wav(SHOTGUN_BLAST, "shotguns", "shotgun")),
        ] {
            assert_valid_pcm_wav(tag, &wav);
        }
    }

    #[test]
    fn valley_alarm_stages(){
        for n in 1..=3 {
            let wav=super::alarm_wav(n);
            assert_valid_pcm_wav("guard",&wav);
            assert_eq!(wav.len(),44+2*6100*n);
            for pulse in wav[44..].chunks_exact(12200){
                let peak=pulse.chunks_exact(2).map(|s|i16::from_le_bytes([s[0],s[1]]).unsigned_abs()).max().unwrap();
                assert!(peak>20000);
            }
        }
    }
    fn assert_valid_pcm_wav(name: &str, bytes: &[u8]) {
        assert!(bytes.len() > 44, "{name}: file too short");
        assert_eq!(&bytes[0..4], b"RIFF", "{name}: missing RIFF");
        assert_eq!(&bytes[8..12], b"WAVE", "{name}: missing WAVE");

        let mut offset = 12usize;
        let mut fmt_ok = false;
        let mut channels = 0u16;
        let mut data_slice: Option<&[u8]> = None;

        while offset + 8 <= bytes.len() {
            let id = &bytes[offset..offset + 4];
            let size =
                u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
            let payload_start = offset + 8;
            let payload_end = payload_start + size;
            assert!(payload_end <= bytes.len(), "{name}: truncated chunk");
            let payload = &bytes[payload_start..payload_end];

            if id == b"fmt " {
                assert!(size >= 16, "{name}: fmt chunk too small");
                let format = u16::from_le_bytes([payload[0], payload[1]]);
                channels = u16::from_le_bytes([payload[2], payload[3]]);
                let sample_rate = u32::from_le_bytes(payload[4..8].try_into().unwrap());
                let bits = u16::from_le_bytes([payload[14], payload[15]]);
                assert_eq!(format, 1, "{name}: expected PCM format");
                assert!(matches!(channels, 1 | 2), "{name}: expected mono or stereo");
                assert_eq!(sample_rate, 44100, "{name}: expected 44100 Hz");
                assert_eq!(bits, 16, "{name}: expected 16-bit PCM");
                fmt_ok = true;
            } else if id == b"data" {
                data_slice = Some(payload);
            }

            offset = payload_end + (size & 1);
        }

        assert!(fmt_ok, "{name}: missing fmt chunk");
        let data = data_slice.expect("missing data chunk");
        assert!(!data.is_empty(), "{name}: empty data chunk");
        assert_eq!(
            data.len() % (usize::from(channels) * 2),
            0,
            "{name}: unaligned PCM frames"
        );

        let peak = data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                f32::from(i16::from_le_bytes([pair[0], pair[1]]).saturating_abs()) / 32768.0
            })
            .fold(0.0_f32, f32::max);
        assert!(
            peak > 0.10 && peak <= 0.99,
            "{name}: unexpected peak {peak:.3}"
        );
    }

    #[test]
    fn all_embedded_wav_assets_match_quad_snd_native_pcm_format() {
        assert_eq!(EMBEDDED_WAVS.len(), 59);
        for &(name, bytes) in EMBEDDED_WAVS {
            assert_valid_pcm_wav(name, bytes);
        }
    }

    #[test]
    fn synthesized_grenade_wavs_match_quad_snd_native_pcm_format() {
        let wavs = synth_grenade_wavs();
        let names = [
            "pin_pull",
            "throw",
            "bounce",
            "frag_explode",
            "smoke_deploy",
            "fire_ignite",
        ];
        for (name, bytes) in names.into_iter().zip(&wavs) {
            assert_valid_pcm_wav(name, bytes);
        }
    }

    #[test]
    fn synthesized_crossbow_wavs_match_quad_snd_native_pcm_format() {
        let wavs = synth_crossbow_wavs();
        for (name, bytes) in ["crossbow_fire", "crossbow_draw", "crossbow_latch"]
            .into_iter()
            .zip(&wavs)
        {
            assert_valid_pcm_wav(name, bytes);
        }
    }

    #[test]
    fn synthesized_feedback_wavs_match_quad_snd_native_pcm_format() {
        let wavs = synth_feedback_wavs();
        for (name, bytes) in ["hit_confirm", "kill_confirm"].into_iter().zip(&wavs) {
            assert_valid_pcm_wav(name, bytes);
        }
    }
}

fn valley_foley() -> (Vec<u8>, Vec<u8>) {
    let mut seed = 129u32;
    let mut wood = Vec::new();
    let mut water = Vec::new();
    let (mut low, mut body, mut deep) = (0., 0., 0.);
    for i in 0..13000 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = seed as i32 as f32 / i32::MAX as f32;
        low += 0.18 * (noise - low);
        let t = i as f32 / 44100.;
        let u = (t - 0.073).max(0.);
        wood.push(
            (0.5 * (690. * t).sin() + 0.25 * noise) * (-39. * t).exp()
                + 0.56 * (1580. * u).sin() * (-52. * u).exp(),
        );
        // Two low-passed surges and a short rising bubble, taper before the next run step.
        body += 0.115 * (low - body);
        deep += 0.067 * (body - deep);
        if i < 7938 {
            let attack = (t / 0.029).min(1.);
            let envelope = attack
                * attack
                * (3. - 2. * attack)
                * (-13. * t).exp()
                * ((0.18 - t) / 0.045).min(1.);
            let bubble = (t * (940. + 2500. * t)).sin();
            water.push((1.08 * deep + 0.16 * body + 0.068 * bubble) * envelope);
        }
    }
    (encode_mono_wav(&wood), encode_mono_wav(&water))
}
fn pan_wav(src: &[u8], pan: f32) -> Vec<u8> {
    let pcm = decode_wav_mono(src);
    let samples = pcm
        .into_iter()
        .flat_map(|s| [s * ((1. - pan) * 0.5).sqrt(), s * ((1. + pan) * 0.5).sqrt()])
        .collect::<Vec<_>>();
    let mut out = encode_mono_wav(&samples);
    out[22..24].copy_from_slice(&2u16.to_le_bytes());
    out[28..32].copy_from_slice(&176400u32.to_le_bytes());
    out[32..34].copy_from_slice(&4u16.to_le_bytes());
    out
}
fn glass_wav() -> Vec<u8> {
    let mut seed = 39u32;
    let samples: Vec<_> = (0..10000)
        .map(|i| {
            let t = i as f32 / 44100.;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let crack = 0.21 * seed as i32 as f32 / i32::MAX as f32 * (-95. * t).exp();
            crack
                + [1270., 2300., 1670., 3200., 1990.]
                    .into_iter()
                    .enumerate()
                    .map(|(j, hz)| {
                        let u = (t - j as f32 * 0.019).max(0.);
                        0.13 * (u * hz * std::f32::consts::TAU).sin() * (-36. * u).exp()
                    })
                    .sum::<f32>()
        })
        .collect();
    encode_mono_wav(&samples)
}

#[derive(Default)]
struct WaterGate {
    sources: [Option<std::time::Instant>; 32],
    last: Option<std::time::Instant>,
}
impl WaterGate {
    fn allow(&mut self, source: Option<usize>, now: std::time::Instant) -> bool {
        let slot = &mut self.sources[source.unwrap_or(0).min(31)];
        if slot.is_some_and(|t| now.duration_since(t).as_millis() < 165)
            || self
                .last
                .is_some_and(|t| now.duration_since(t).as_millis() < 90)
        {
            return false;
        }
        *slot = Some(now);
        self.last = Some(now);
        true
    }
}

impl GameAudio {
    pub fn item(&self) {
        emit(&self.spatial[24*9+4],self.effective_gain()*0.49);
    }
    pub fn glass(
        &self,
        board: &crate::editor::board::Board,
        eye: Vec2,
        pos: Vec2,
        view: crate::arena::MapView,
    ) {
        let event =
            crate::sound_print::SoundEvent::new(None, pos, crate::sound_print::SoundKind::Crate);
        if let Some((p, d)) = crate::sound_print::propagate_sound_on_board(board, eye, event) {
            let pan = view.screen_direction(p - eye).normalize_or_zero().x;
            let channel = (4. + 4. * pan).round() as usize;
            emit(
                &self.spatial[if board.survey().is_some() {22 * 9 + channel}else{8 * 9 + channel}],
                self.effective_gain() * (1. - d / event.loudness) * 0.58,
            );
        }
    }

    pub fn exercise(
        &mut self,
        board: &crate::editor::board::Board,
        eye: Vec2,
        e: crate::sound_print::SoundEvent,
        view: crate::arena::MapView,
    ) {
        if let Some((p, d)) = crate::sound_print::propagate_sound_on_board(board, eye, e) {
            self.spatial_cue(board, eye, e, view, p, d);
        }
    }
    pub fn spatial_cue(
        &mut self,
        board: &crate::editor::board::Board,
        eye: Vec2,
        e: crate::sound_print::SoundEvent,
        view: crate::arena::MapView,
        apparent: Vec2,
        dist: f32,
    ) {
        use crate::sound_print::SoundKind::*;
        let i = match e.kind {
            WalkStep | RunStep => {
                let t=crate::editor::board::cell(e.pos);
                let surface=if board.on_cruise(e.pos){3}else if board.water(e.pos){2}else if board.side()>=255 && board.in_bounds(t) {match board.material(t.x,t.y){
                    b'='|b'i'|b'A'|b'B'|b'b'|b'c'|b'd'|b'l'=>3,
                    // Keep stone/cobble on hard boots; route snow (S/P) & sand (s) to soft terrain steps.
                    b'I'|b'r'|b'p'|b'o'|b'k'=>1,
                    _=>0,
                }} else {0};
                let index=&mut self.step_index[e.source.unwrap_or(0).min(31)][surface];
                // Audio variation must never consume the simulation RNG.
                self.foley_seed=self.foley_seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let n=[3,3,3,2][surface];
                *index=(*index+1+(self.foley_seed>>16) as usize%(n-1))%n;
                9+surface*3+*index
            },
            Crate =>match e.door {1=>20,2=>21,3=>25,_=>23},

            Explosion => 5,

            JumpLand => 2,
            Gunshot | HeavyShot => 3,
            Reload => 4,
            _ => return,
        };
        if e.loudness > dist {
            if (i == 7 || (15..=17).contains(&i)) && !self.water_gate.allow(e.source, std::time::Instant::now()) {
                return;
            }
            let pan = view.screen_direction(apparent - eye).normalize_or_zero().x;
            let channel = (4. + 4. * pan).round() as usize;
            emit(
                &self.spatial[i * 9 + channel],
                self.effective_gain() * (1. - dist / e.loudness) * match (i,e.kind) {
                    (9..=19,kind)=> (if kind==WalkStep {0.43}else{0.65})*(0.94+(self.foley_seed&255) as f32*0.00047),
                    (3,_) if e.door==4=>0.16,
                    (25,_)=>0.32,
                    (2,_)=>0.36,
                    _=>0.65,
                },
            );
        }
    }
}

#[test]
fn training_stereo_pcm() {
    let [_, _, _, frag_wav, _, _] = synth_grenade_wavs();
    let (door, splash) = valley_foley();
    for src in [
        STEP_WALK_1,
        STEP_RUN_1,
        LAND,
        SHOT_1,
        MAGAZINE_INSERT,
        &frag_wav,
        &door,
        &splash,
    ] {
        for pan in [-1., 1.] {
            let data = pan_wav(src, pan);
            assert_eq!(data[22], 2);
            let mut energy = [0u64; 2];
            for pair in data[44..].chunks_exact(4) {
                for i in 0..2 {
                    energy[i] +=
                        i16::from_le_bytes([pair[i * 2], pair[i * 2 + 1]]).unsigned_abs() as u64;
                }
            }
            assert_eq!(energy[(pan < 0.) as usize], 0);
            assert!(energy[(pan > 0.) as usize] > 0);
        }
    }
}

#[test]
fn airlift_procedural_wavs_valid_44100_pcm() {
    for (idx, wav) in synth_airlift_wavs().iter().enumerate() {
        assert!(wav.len() > 44 + 4000, "airlift wav {idx} too short");
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        let sr = u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]);
        assert_eq!(sr, 44100, "airlift wav {idx} sample rate must be 44100");
        let peak = wav[44..]
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs())
            .max()
            .unwrap_or(0);
        assert!(peak > 2500, "airlift wav {idx} peak {peak} too quiet");
    }
}

#[cfg(test)]
fn legacy_valley_foley() -> (Vec<u8>, Vec<u8>) {
    let mut seed = 129u32;
    let mut wood = Vec::new();
    let mut water = Vec::new();
    let mut low = 0.;
    for i in 0..13000 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = seed as i32 as f32 / i32::MAX as f32;
        low += 0.18 * (noise - low);
        let t = i as f32 / 44100.;
        let u = (t - 0.073).max(0.);
        wood.push(
            (0.5 * (690. * t).sin() + 0.25 * noise) * (-39. * t).exp()
                + 0.56 * (1580. * u).sin() * (-52. * u).exp(),
        );
        water.push(
            (1.3 * low + 0.12 * (t * (2490. + 11500. * t)).sin())
                * (-13. * t).exp()
                * (t * 190.).min(1.),
        );
    }
    (encode_mono_wav(&wood), encode_mono_wav(&water))
}

#[test]
fn survival_water_mix() {
    use std::time::{Instant, Duration};
    let mut animation = crate::hero::HeroAnimation::default();
    let mut gate = WaterGate::default();
    let start = Instant::now();
    let mut times = vec![];
    for frame in 0..240 {
        if animation
            .advance_with_motion(1. / 60., true, true, false, false)
            .is_some()
        {
            let now = start + Duration::from_secs_f64(frame as f64 / 60.);
            assert!(gate.allow(Some(0), now));
            assert!(!gate.allow(Some(0), now + Duration::from_millis(120)));
            assert!(!gate.allow(Some(1), now + Duration::from_millis(40)));
            times.push(frame * 735);
        }
    }
    println!("water step samples at 44100 Hz {times:?}");
    assert!(times.len() >= 18);
    let mut peaks = vec![];
    for (label, wav) in [("before", legacy_valley_foley().1), ("after", valley_foley().1)] {
        let pcm = decode_wav_mono(&pan_wav(&wav, 0.));
        let mut mix = vec![0f32; 44100 * 5];
        for &i in &times {
            for (sample, v) in mix[i..].iter_mut().zip(&pcm) {
                *sample += v * 0.65;
            }
        }
        peaks.push(mix.iter().map(|s| s.abs()).fold(0., f32::max));
        if let Ok(dir) = std::env::var("VALLEY_WAV") {
            std::fs::write(format!("{dir}/{label}.wav"), encode_mono_wav(&mix)).unwrap();
        }
    }
    assert!(peaks[1] < peaks[0] * 0.65);
}

#[test]
fn valley_audio_baseline(){
    if let Ok(dir)=std::env::var("VALLEY_WAV") {
        let (door,water)=valley_foley();
        let mut mix=vec![];
        for s in [STEP_WALK_1,STEP_RUN_1,LAND,&water,&door,&glass_wav()]{
            mix.extend(decode_wav_mono(s));
            mix.extend([0.;8820]);
        }
        std::fs::write(format!("{dir}/before.wav"),encode_mono_wav(&mix)).unwrap();
    }
}

fn air_wav(impact: bool) -> Vec<u8> {
    let samples: Vec<_> = (0..22050)
        .map(|i| {
            let t = i as f32 / 44100.;
            let a = std::f32::consts::TAU * t;
            if impact {
                ((a * (94. - 75. * t)).sin() * 0.74 + (a * 153.).sin() * 0.21) * (-13. * t).exp()
            } else {
                let pulse = 0.64 + 0.26 * (a * 18.).sin();
                let env = (t * 7.).min(1.).min((0.5 - t) * 7.);
                env * pulse
                    * ((a * 56.).sin() * 0.52 + (a * 112.).sin() * 0.26 + (a * 173.).sin() * 0.18)
            }
        })
        .collect();
    encode_mono_wav(&samples)
}
impl GameAudio {
    pub fn air(&mut self, game: &crate::game::Game) {
        let Some(b) = &game.battle else { return };
        let Some(r) = &b.survival else { return };
        let p = game.camera_subject();
        let gain = self.effective_gain();
        if b.time < self.last_air_time {
            self.last_engine = -1.;
            self.last_air_time = -1.;
        }
        if let Some(f) = &r.air.flight
            && b.time - f.start < crate::editor::combat::survival::TRANSIT
            && b.time - self.last_engine >= 0.25
        {
            self.last_engine = b.time;
            let d = p.distance(f.position(b.time)) / 610.;
            emit(&self.engine, gain * (0.035 + 0.8 / (1. + d * d)));
        }
        for c in &r.air.crates {
            let at = c.released + crate::editor::combat::survival::DESCENT;
            if c.landed && self.last_air_time < at && b.time - at < 0.5 {
                emit(&self.impact, gain * atten(c.point.into(), p, 650.));
            }
        }
        self.last_air_time = b.time;
    }
}
