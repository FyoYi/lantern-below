use crate::json_io::JsonValue;
use crate::localization::settings_dir;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};
use std::{fs, io};

pub(crate) mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded_configs.rs"));
}

#[allow(dead_code)]
pub fn embedded_weapon_json(filename: &str) -> Option<&'static str> {
    embedded::EMBEDDED_WEAPON_JSONS
        .iter()
        .find(|&&(name, _)| name == filename)
        .map(|&(_, text)| text)
}

#[allow(dead_code)]
pub fn embedded_preset(slot: usize) -> Option<&'static str> {
    embedded::EMBEDDED_PRESETS
        .iter()
        .find(|&&(idx, _)| idx == slot)
        .map(|&(_, text)| text)
}

/// Returns the shared project `config/` directory when running inside the workspace,
/// falling back to `settings_dir()` if no workspace folder is reachable.
pub fn config_root() -> PathBuf {
    if Path::new("config").is_dir() || Path::new("assets").is_dir() {
        return PathBuf::from("config");
    }
    if let Some(manifest) = option_env!("CARGO_MANIFEST_DIR") {
        let p = Path::new(manifest).join("config");
        if p.is_dir() || Path::new(manifest).join("assets").is_dir() {
            return p;
        }
    }
    settings_dir().join("config")
}

pub fn config_weapons_dir() -> PathBuf {
    config_root().join("weapons")
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CombatBalance {
    pub ammo_start_9: u16,
    pub ammo_start_556: u16,
    pub ammo_start_762: u16,
    pub ammo_start_shell: u16,
    pub ammo_start_bolt: u16,
    pub ammo_box_9: u16,
    pub ammo_box_556: u16,
    pub ammo_box_762: u16,
    pub ammo_box_shell: u16,
    pub ammo_box_bolt: u16,
    pub brake_recoil: u16,
    pub brake_spread: u16,
    pub grip_recoil: u16,
    pub grip_spread: u16,
    pub max_hp: f32,
    pub armor_bullet_reduction_pct: [u32; 4],
    pub armor_melee_reduction_pct: [u32; 4],
    pub armor_throwable_reduction_pct: [u32; 4],
    pub armor_durability_points: [u32; 4],
    pub frag_max_damage: f32,
    pub frag_min_damage: f32,
    pub frag_radius: f32,
    pub frag_fuse: f32,
    pub smoke_radius: f32,
    pub smoke_duration: f32,
    pub smoke_fuse: f32,
    pub smoke_blind_duration: f32,
    pub fire_dps: f32,
    pub burn_dps: f32,
    pub fire_duration: f32,
    pub burn_duration: f32,
    pub fire_spread_radius: f32,
    pub spawn_invuln: f32,
    pub respawn_delay: f32,
    pub tdm_weapon_lock_lives: u8,
    pub regen_delay: f32,
    pub regen_cap: f32,
    pub pin_pull_time: f32,
    pub min_throw_range: f32,
    pub max_throw_range: f32,
    pub stack_limit: f32,
    pub frag_wood_radius: f32,
    pub frag_wood_damage: f32,
    pub fire_step_delay: f32,
    pub fire_max_patches: f32,
    pub fire_tick_interval: f32,
    pub pack1: f32,
    pub pack2: f32,
    pub pack3: f32,
    pub burden: f32,
    pub reload_scale: f32,
    pub air_scale: f32,
    pub ads_turn: f32,
    pub friendly_bullet: f32,
    pub friendly_melee: f32,
    pub friendly_throw: f32,
    pub streak_gold: f32,
    pub ads_view: f32,
    pub slash_cooldown: f32,
    pub slash_arc_deg: f32,
    pub carbine_starting_ammo: f32,
    pub carbine_caliber: f32,
    pub shotgun_starting_ammo: f32,
    pub shotgun_caliber: f32,
    pub crossbow_starting_ammo: f32,
    pub crossbow_caliber: f32,
    pub pistol_starting_ammo: f32,
    pub pistol_caliber: f32,
    pub rifle_starting_ammo: f32,
    pub rifle_caliber: f32,
    pub catalog2_starting_ammo: f32,
    pub frost_starting_ammo: f32,
    pub catalog2_caliber: f32,
    pub frost_caliber: f32,
    pub bandage_hp: f32,
    pub bandage_time: f32,
    pub kit_time: f32,
    pub drink_time: f32,
    pub drink_duration: f32,
    pub drink_rate: f32,
    pub regen_rate: f32,
    pub hit_merge_window: f32,
    pub walk_speed: f32,
    pub run_speed: f32,
    pub aim_walk_scale: f32,
    pub jump_speed: f32,
    pub gravity: f32,
    pub sound_walk_step: f32,
    pub sound_run_step: f32,
    pub sound_jump_land: f32,
    pub sound_grenade_bounce: f32,
    pub sound_grenade: f32,
    pub sound_explosion: f32,
    pub sound_crate: f32,
    pub sound_detour_penalty: f32,
    pub loss_low: f32,
    pub loss_tree: f32,
    pub loss_glass: f32,
    pub loss_door: f32,
    pub loss_wood: f32,
    pub loss_stone: f32,
    pub loss_shell: f32,
    pub sound_speed: f32,
    pub cp_target_score: f32,
    pub cp_score_rate: f32,
    pub cp_zone_duration: f32,
    pub cp_zone_radius: f32,
    pub cp_start_gold: u32,
    pub cp_kill_gold: u32,
    pub cp_zone_gold_rate: f32,
    pub shop_price_pistol: u32,
    pub shop_price_dagger: u32,
    pub shop_price_spear: u32,
    pub shop_price_smg: u32,
    pub shop_price_shotgun: u32,
    pub shop_price_crossbow: u32,
    pub shop_price_carbine: u32,
    pub shop_price_sniper: u32,
    pub shop_price_armor_lv1: u32,
    pub shop_price_armor_lv2: u32,
    pub shop_price_armor_lv3: u32,
    pub shop_price_frag: u32,
    pub shop_price_smoke: u32,
    pub shop_price_incendiary: u32,
    pub shop_price_ammo: u32,
}

impl Default for CombatBalance {
    fn default() -> Self {
        Self {
            ammo_start_9: 45,
            ammo_start_556: 60,
            ammo_start_762: 20,
            ammo_start_shell: 12,
            ammo_start_bolt: 8,
            ammo_box_9: 30,
            ammo_box_556: 30,
            ammo_box_762: 15,
            ammo_box_shell: 8,
            ammo_box_bolt: 6,
            brake_recoil: 85,
            brake_spread: 90,
            grip_recoil: 80,
            grip_spread: 100,
            max_hp: 100.,
            armor_bullet_reduction_pct: [0, 30, 45, 60],
            armor_melee_reduction_pct: [0, 15, 23, 30],
            armor_throwable_reduction_pct: [0, 10, 20, 30],
            armor_durability_points: [0, 100, 100, 100],
            frag_max_damage: 9.5,
            frag_min_damage: 2.8,
            frag_radius: 76.0,
            frag_fuse: 2.5,
            smoke_radius: 72.0,
            smoke_duration: 11.0,
            smoke_fuse: 2.2,
            smoke_blind_duration: 0.65,
            fire_dps: 1.75,
            burn_dps: 0.85,
            fire_duration: 6.5,
            burn_duration: 3.0,
            fire_spread_radius: 66.0,
            spawn_invuln: 1.0,
            respawn_delay: 5.0,
            tdm_weapon_lock_lives: 1,
            regen_delay: 5.0,
            regen_cap: 100.0,
            pin_pull_time: 0.42,
            min_throw_range: 18.0,
            max_throw_range: 220.0,
            stack_limit: 3.0,
            frag_wood_radius: 52.0,
            frag_wood_damage: 550.0,
            fire_step_delay: 0.085,
            fire_max_patches: 26.0,
            fire_tick_interval: 0.35,
            pack1: 150.0,
            pack2: 200.0,
            pack3: 250.0,
            burden: 0.0,
            reload_scale: 1.0,
            air_scale: 1.0,
            ads_turn: 1.0,
            friendly_bullet: 0.0,
            friendly_melee: 0.0,
            friendly_throw: 100.0,
            streak_gold: 0.0,
            ads_view: 1.0,
            slash_cooldown: 0.27,
            slash_arc_deg: 120.0,
            carbine_starting_ammo: 60.0,
            carbine_caliber: 1.0,
            shotgun_starting_ammo: 12.0,
            shotgun_caliber: 3.0,
            crossbow_starting_ammo: 8.0,
            crossbow_caliber: 4.0,
            pistol_starting_ammo: 45.0,
            pistol_caliber: 0.0,
            rifle_starting_ammo: 20.0,
            rifle_caliber: 2.0,
            catalog2_starting_ammo: 45.0,
            frost_starting_ammo: 8.0,
            catalog2_caliber: 0.0,
            frost_caliber: 5.0,
            bandage_hp: 12.,
            bandage_time: 3.,
            kit_time: 6.,
            drink_time: 4.,
            drink_duration: 30.,
            drink_rate: 1.,
            regen_rate: 0.8,
            hit_merge_window: 0.035,
            walk_speed: 74.0,
            run_speed: 128.0,
            aim_walk_scale: 0.4,
            jump_speed: 122.0,
            gravity: 350.0,
            sound_walk_step: 82.0,
            sound_run_step: 155.0,
            sound_jump_land: 130.0,
            sound_grenade_bounce: 115.0,
            sound_grenade: 250.0,
            sound_explosion: 480.0,
            sound_crate: 240.0,
            sound_detour_penalty: 0.25,
            loss_low: 20.,
            loss_tree: 30.,
            loss_glass: 50.,
            loss_door: 80.,
            loss_wood: 95.,
            loss_stone: 130.,
            loss_shell: 220.,
            sound_speed: 520.0,
            cp_target_score: 150.0,
            cp_score_rate: 2.0,
            cp_zone_duration: 100.0,
            cp_zone_radius: 72.0,
            cp_start_gold: 120,
            cp_kill_gold: 140,
            cp_zone_gold_rate: 8.0,
            shop_price_pistol: 0,
            shop_price_dagger: 0,
            shop_price_spear: 120,
            shop_price_smg: 180,
            shop_price_shotgun: 220,
            shop_price_crossbow: 240,
            shop_price_carbine: 300,
            shop_price_sniper: 420,
            shop_price_armor_lv1: 80,
            shop_price_armor_lv2: 180,
            shop_price_armor_lv3: 320,
            shop_price_frag: 70,
            shop_price_smoke: 50,
            shop_price_incendiary: 80,
            shop_price_ammo: 30,
        }
    }
}

impl CombatBalance {
    pub fn path() -> PathBuf {
        config_root().join("combat.json")
    }

    #[cfg_attr(test, allow(dead_code))]
    pub fn factory() -> Self {
        let mut out = Self::default();
        if let Some(raw) = embedded::EMBEDDED_COMBAT_JSON
            && let Some(root) = JsonValue::parse(raw)
        {
            out.apply_json(&root);
        }
        out
    }

    pub fn load() -> Self {
        let mut out = Self::factory();
        if let Ok(raw) = fs::read_to_string(Self::path())
            && let Some(root) = JsonValue::parse(&raw)
        {
            out.apply_json(&root);
        }
        out
    }

    #[allow(dead_code)]
    pub fn save(&self) -> io::Result<()> {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        self.to_json().save_changes(&path, &Self::load().to_json())
    }

    pub fn apply_json(&mut self, root: &JsonValue) {
        let read_u32_3 = |key: &str, dst: &mut [u32; 4]| {
            if let Some(arr) = root.get(key).and_then(JsonValue::as_array) {
                for (i, item) in arr.iter().take(3).enumerate() {
                    if let Some(v) = item.as_u32() {
                        dst[i + 1] = v.min(if key == "armor_durability_points" {
                            655
                        } else {
                            100
                        });
                    }
                }
            }
        };
        read_u32_3(
            "armor_bullet_reduction_pct",
            &mut self.armor_bullet_reduction_pct,
        );
        read_u32_3(
            "armor_melee_reduction_pct",
            &mut self.armor_melee_reduction_pct,
        );
        read_u32_3(
            "armor_throwable_reduction_pct",
            &mut self.armor_throwable_reduction_pct,
        );
        read_u32_3("armor_durability_points", &mut self.armor_durability_points);

        let read_f32 = |key: &str, dst: &mut f32, min: f32, max: f32| {
            if let Some(v) = root.f32_field(key) {
                *dst = v.clamp(min, max);
            }
        };
        if let Some(v) = root.f32_field("ammo_start_9") {
            BalanceField::AmmoStart9.set(self, v);
        }
        if let Some(v) = root.f32_field("ammo_start_556") {
            BalanceField::AmmoStart556.set(self, v);
        }
        if let Some(v) = root.f32_field("ammo_start_762") {
            BalanceField::AmmoStart762.set(self, v);
        }
        if let Some(v) = root.f32_field("ammo_start_shell") {
            BalanceField::AmmoStartShell.set(self, v);
        }
        if let Some(v) = root.f32_field("ammo_start_bolt") {
            BalanceField::AmmoStartBolt.set(self, v);
        }
        if let Some(v) = root.f32_field("ammo_box_9") {
            BalanceField::AmmoBox9.set(self, v);
        }
        if let Some(v) = root.f32_field("ammo_box_556") {
            BalanceField::AmmoBox556.set(self, v);
        }
        if let Some(v) = root.f32_field("ammo_box_762") {
            BalanceField::AmmoBox762.set(self, v);
        }
        if let Some(v) = root.f32_field("ammo_box_shell") {
            BalanceField::AmmoBoxShell.set(self, v);
        }
        if let Some(v) = root.f32_field("ammo_box_bolt") {
            BalanceField::AmmoBoxBolt.set(self, v);
        }
        if let Some(v) = root.f32_field("brake_recoil") {
            BalanceField::BrakeRecoil.set(self, v);
        }
        if let Some(v) = root.f32_field("brake_spread") {
            BalanceField::BrakeSpread.set(self, v);
        }
        if let Some(v) = root.f32_field("grip_recoil") {
            BalanceField::GripRecoil.set(self, v);
        }
        if let Some(v) = root.f32_field("grip_spread") {
            BalanceField::GripSpread.set(self, v);
        }
        read_f32("max_hp", &mut self.max_hp, 1., 655.);
        read_f32("frag_max_damage", &mut self.frag_max_damage, 0.5, 100.0);
        read_f32("frag_min_damage", &mut self.frag_min_damage, 0.0, 100.0);
        read_f32("frag_radius", &mut self.frag_radius, 8.0, 400.0);
        read_f32("frag_fuse", &mut self.frag_fuse, 0.3, 10.0);
        read_f32("smoke_radius", &mut self.smoke_radius, 12.0, 300.0);
        read_f32("smoke_duration", &mut self.smoke_duration, 1.0, 60.0);
        read_f32("smoke_fuse", &mut self.smoke_fuse, 0.2, 10.0);
        read_f32(
            "smoke_blind_duration",
            &mut self.smoke_blind_duration,
            0.0,
            3.0,
        );
        read_f32("fire_dps", &mut self.fire_dps, 0.1, 30.0);
        read_f32("burn_dps", &mut self.burn_dps, 0.0, 20.0);
        read_f32("fire_duration", &mut self.fire_duration, 0.5, 30.0);
        read_f32("burn_duration", &mut self.burn_duration, 0.2, 20.0);
        read_f32(
            "fire_spread_radius",
            &mut self.fire_spread_radius,
            12.0,
            240.0,
        );
        read_f32("spawn_invuln", &mut self.spawn_invuln, 0.0, 10.0);
        read_f32("respawn_delay", &mut self.respawn_delay, 0.5, 30.0);
        read_f32("regen_delay", &mut self.regen_delay, 0.5, 30.0);
        read_f32("regen_cap", &mut self.regen_cap, 1.0, 100.0);
        read_f32("pin_pull_time", &mut self.pin_pull_time, 0.01, 5.0);
        read_f32("min_throw_range", &mut self.min_throw_range, 1.0, 100.0);
        read_f32("max_throw_range", &mut self.max_throw_range, 100.0, 600.0);
        if let Some(v) = root.f32_field("stack_limit") {
            BalanceField::StackLimit.set(self, v)
        }
        read_f32("frag_wood_radius", &mut self.frag_wood_radius, 0.0, 240.0);
        if let Some(v) = root.f32_field("frag_wood_damage") {
            BalanceField::FragWoodDamage.set(self, v)
        }
        read_f32("fire_step_delay", &mut self.fire_step_delay, 0.005, 2.0);
        if let Some(v) = root.f32_field("fire_max_patches") {
            BalanceField::FireMaxPatches.set(self, v)
        }
        read_f32(
            "fire_tick_interval",
            &mut self.fire_tick_interval,
            0.05,
            2.0,
        );
        if let Some(v) = root.f32_field("pack1") {
            BalanceField::Pack1.set(self, v)
        }
        if let Some(v) = root.f32_field("pack2") {
            BalanceField::Pack2.set(self, v)
        }
        if let Some(v) = root.f32_field("pack3") {
            BalanceField::Pack3.set(self, v)
        }
        read_f32("burden", &mut self.burden, 0.0, 90.0);
        read_f32("reload_scale", &mut self.reload_scale, 0.1, 1.0);
        read_f32("air_scale", &mut self.air_scale, 0.0, 5.0);
        read_f32("ads_turn", &mut self.ads_turn, 0.1, 3.0);
        read_f32("friendly_bullet", &mut self.friendly_bullet, 0.0, 100.0);
        read_f32("friendly_melee", &mut self.friendly_melee, 0.0, 100.0);
        read_f32("friendly_throw", &mut self.friendly_throw, 0.0, 100.0);
        if let Some(v) = root.f32_field("streak_gold") {
            BalanceField::StreakGold.set(self, v)
        }
        read_f32("ads_view", &mut self.ads_view, 0.1, 3.0);
        read_f32("slash_cooldown", &mut self.slash_cooldown, 0.13, 3.0);
        read_f32("slash_arc_deg", &mut self.slash_arc_deg, 1.0, 360.0);
        self.carbine_starting_ammo = self.ammo_start_556 as f32;
        if let Some(v) = root.f32_field("carbine_starting_ammo") {
            BalanceField::CarbineStartingAmmo.set(self, v)
        }
        if let Some(v) = root.f32_field("carbine_caliber") {
            BalanceField::CarbineCaliber.set(self, v)
        }
        self.shotgun_starting_ammo = self.ammo_start_shell as f32;
        if let Some(v) = root.f32_field("shotgun_starting_ammo") {
            BalanceField::ShotgunStartingAmmo.set(self, v)
        }
        if let Some(v) = root.f32_field("shotgun_caliber") {
            BalanceField::ShotgunCaliber.set(self, v)
        }
        self.crossbow_starting_ammo = self.ammo_start_bolt as f32;
        if let Some(v) = root.f32_field("crossbow_starting_ammo") {
            BalanceField::CrossbowStartingAmmo.set(self, v)
        }
        if let Some(v) = root.f32_field("crossbow_caliber") {
            BalanceField::CrossbowCaliber.set(self, v)
        }
        self.pistol_starting_ammo = self.ammo_start_9 as f32;
        if let Some(v) = root.f32_field("pistol_starting_ammo") {
            BalanceField::PistolStartingAmmo.set(self, v)
        }
        if let Some(v) = root.f32_field("pistol_caliber") {
            BalanceField::PistolCaliber.set(self, v)
        }
        self.rifle_starting_ammo = self.ammo_start_762 as f32;
        if let Some(v) = root.f32_field("rifle_starting_ammo") {
            BalanceField::RifleStartingAmmo.set(self, v)
        }
        if let Some(v) = root.f32_field("rifle_caliber") {
            BalanceField::RifleCaliber.set(self, v)
        }
        self.catalog2_starting_ammo = self.ammo_start_9 as f32;
        if let Some(v) = root.f32_field("catalog2_starting_ammo") {
            BalanceField::Catalog2StartingAmmo.set(self, v)
        }
        if let Some(v) = root.f32_field("frost_starting_ammo") {
            BalanceField::FrostStartingAmmo.set(self, v)
        }
        if let Some(v) = root.f32_field("catalog2_caliber") {
            BalanceField::Catalog2Caliber.set(self, v)
        }
        if let Some(v) = root.f32_field("frost_caliber") {
            BalanceField::FrostCaliber.set(self, v)
        }
        read_f32("bandage_hp", &mut self.bandage_hp, 1., 100.);
        read_f32("bandage_time", &mut self.bandage_time, 1., 15.);
        read_f32("kit_time", &mut self.kit_time, 1., 15.);
        read_f32("drink_time", &mut self.drink_time, 1., 15.);
        read_f32("drink_duration", &mut self.drink_duration, 1., 120.);
        read_f32("drink_rate", &mut self.drink_rate, 1., 10.);
        read_f32("regen_rate", &mut self.regen_rate, 0.0, 10.0);
        read_f32("hit_merge_window", &mut self.hit_merge_window, 0.0, 0.25);
        read_f32("walk_speed", &mut self.walk_speed, 20.0, 260.0);
        read_f32("run_speed", &mut self.run_speed, 30.0, 360.0);
        read_f32("aim_walk_scale", &mut self.aim_walk_scale, 0.1, 1.0);
        read_f32("jump_speed", &mut self.jump_speed, 40.0, 300.0);
        read_f32("gravity", &mut self.gravity, 80.0, 1000.0);
        read_f32("sound_walk_step", &mut self.sound_walk_step, 0.0, 1200.0);
        read_f32("sound_run_step", &mut self.sound_run_step, 0.0, 1200.0);
        read_f32("sound_jump_land", &mut self.sound_jump_land, 0.0, 1200.0);
        read_f32(
            "sound_grenade_bounce",
            &mut self.sound_grenade_bounce,
            0.0,
            1200.0,
        );
        read_f32("sound_grenade", &mut self.sound_grenade, 0.0, 1600.0);
        read_f32("sound_explosion", &mut self.sound_explosion, 0.0, 2400.0);
        read_f32("sound_crate", &mut self.sound_crate, 0.0, 1200.0);
        read_f32(
            "sound_detour_penalty",
            &mut self.sound_detour_penalty,
            0.0,
            2.0,
        );
        read_f32("loss_low", &mut self.loss_low, 0., 600.);
        read_f32("loss_tree", &mut self.loss_tree, 0., 600.);
        read_f32("loss_glass", &mut self.loss_glass, 0., 600.);
        read_f32("loss_door", &mut self.loss_door, 0., 600.);
        read_f32("loss_wood", &mut self.loss_wood, 0., 600.);
        read_f32("loss_stone", &mut self.loss_stone, 0., 600.);
        read_f32("loss_shell", &mut self.loss_shell, 0., 600.);
        read_f32("sound_speed", &mut self.sound_speed, 60.0, 2400.0);
        read_f32("cp_target_score", &mut self.cp_target_score, 20.0, 1000.0);
        read_f32("cp_score_rate", &mut self.cp_score_rate, 0.2, 20.0);
        read_f32("cp_zone_duration", &mut self.cp_zone_duration, 15.0, 300.0);
        read_f32("cp_zone_radius", &mut self.cp_zone_radius, 32.0, 180.0);
        read_f32("cp_zone_gold_rate", &mut self.cp_zone_gold_rate, 0.0, 100.0);
        let read_u32 = |key: &str, dst: &mut u32, min: u32, max: u32| {
            if let Some(v) = root.f32_field(key) {
                *dst = (v.round() as i64).clamp(i64::from(min), i64::from(max)) as u32;
            }
        };
        read_u32("cp_start_gold", &mut self.cp_start_gold, 0, 2000);
        read_u32("cp_kill_gold", &mut self.cp_kill_gold, 0, 1000);
        read_u32("shop_price_pistol", &mut self.shop_price_pistol, 0, 2000);
        read_u32("shop_price_dagger", &mut self.shop_price_dagger, 0, 2000);
        read_u32("shop_price_spear", &mut self.shop_price_spear, 0, 2000);
        read_u32("shop_price_smg", &mut self.shop_price_smg, 0, 2000);
        read_u32("shop_price_shotgun", &mut self.shop_price_shotgun, 0, 2000);
        read_u32(
            "shop_price_crossbow",
            &mut self.shop_price_crossbow,
            0,
            2000,
        );
        read_u32("shop_price_carbine", &mut self.shop_price_carbine, 0, 2000);
        read_u32("shop_price_sniper", &mut self.shop_price_sniper, 0, 2000);
        read_u32(
            "shop_price_armor_lv1",
            &mut self.shop_price_armor_lv1,
            0,
            2000,
        );
        read_u32(
            "shop_price_armor_lv2",
            &mut self.shop_price_armor_lv2,
            0,
            2000,
        );
        read_u32(
            "shop_price_armor_lv3",
            &mut self.shop_price_armor_lv3,
            0,
            2000,
        );
        read_u32("shop_price_frag", &mut self.shop_price_frag, 0, 2000);
        read_u32("shop_price_smoke", &mut self.shop_price_smoke, 0, 2000);
        read_u32(
            "shop_price_incendiary",
            &mut self.shop_price_incendiary,
            0,
            2000,
        );
        read_u32("shop_price_ammo", &mut self.shop_price_ammo, 0, 2000);
        if let Some(v) = root.f32_field("tdm_weapon_lock_lives") {
            self.tdm_weapon_lock_lives = (v.round() as i64).clamp(0, 4) as u8;
        }
    }

    pub fn weapon_shop_price(&self, kind: crate::weapon::WeaponKind) -> u32 {
        use crate::weapon::{FIREARMS, WeaponKind};
        match kind {
            WeaponKind::Dagger | WeaponKind::Saber => self.shop_price_dagger,
            WeaponKind::Spear => self.shop_price_spear,
            WeaponKind::Pistol => self.shop_price_pistol,
            WeaponKind::Shotgun => self.shop_price_shotgun,
            WeaponKind::Crossbow => self.shop_price_crossbow,
            WeaponKind::Carbine => self.shop_price_carbine,
            WeaponKind::Rifle => self.shop_price_carbine,
            _ => match kind
                .asset_index()
                .and_then(|i| FIREARMS.get(i))
                .map(|a| a.group)
            {
                Some("pistols") => self.shop_price_pistol,
                Some("smgs") => self.shop_price_smg,
                Some("snipers") => self.shop_price_sniper,
                _ => self.shop_price_carbine,
            },
        }
    }

    pub fn armor_shop_price(&self, level: crate::armor::ArmorLevel) -> u32 {
        use crate::armor::ArmorLevel;
        match level {
            ArmorLevel::None => 0,
            ArmorLevel::Lv1 => self.shop_price_armor_lv1,
            ArmorLevel::Lv2 => self.shop_price_armor_lv2,
            ArmorLevel::Lv3 => self.shop_price_armor_lv3,
        }
    }

    pub fn throwable_shop_price(&self, kind: crate::grenade::GrenadeKind) -> u32 {
        use crate::grenade::GrenadeKind;
        match kind {
            GrenadeKind::Frag => self.shop_price_frag,
            GrenadeKind::Smoke => self.shop_price_smoke,
            GrenadeKind::Incendiary => self.shop_price_incendiary,
        }
    }

    #[allow(dead_code)]
    pub fn to_json(&self) -> JsonValue {
        let u32_3 = |arr: [u32; 4]| {
            JsonValue::Array(
                arr[1..]
                    .iter()
                    .map(|&v| JsonValue::Number(f64::from(v)))
                    .collect(),
            )
        };
        let num = |v: f32| JsonValue::Number(f64::from(v));
        JsonValue::Object(vec![
            ("ammo_start_9".into(), num(self.ammo_start_9 as f32)),
            ("ammo_start_556".into(), num(self.ammo_start_556 as f32)),
            ("ammo_start_762".into(), num(self.ammo_start_762 as f32)),
            ("ammo_start_shell".into(), num(self.ammo_start_shell as f32)),
            ("ammo_start_bolt".into(), num(self.ammo_start_bolt as f32)),
            ("ammo_box_9".into(), num(self.ammo_box_9 as f32)),
            ("ammo_box_556".into(), num(self.ammo_box_556 as f32)),
            ("ammo_box_762".into(), num(self.ammo_box_762 as f32)),
            ("ammo_box_shell".into(), num(self.ammo_box_shell as f32)),
            ("ammo_box_bolt".into(), num(self.ammo_box_bolt as f32)),
            ("brake_recoil".into(), num(self.brake_recoil as f32)),
            ("brake_spread".into(), num(self.brake_spread as f32)),
            ("grip_recoil".into(), num(self.grip_recoil as f32)),
            ("grip_spread".into(), num(self.grip_spread as f32)),
            ("max_hp".into(), num(self.max_hp)),
            (
                "armor_bullet_reduction_pct".into(),
                u32_3(self.armor_bullet_reduction_pct),
            ),
            (
                "armor_melee_reduction_pct".into(),
                u32_3(self.armor_melee_reduction_pct),
            ),
            (
                "armor_throwable_reduction_pct".into(),
                u32_3(self.armor_throwable_reduction_pct),
            ),
            (
                "armor_durability_points".into(),
                u32_3(self.armor_durability_points),
            ),
            ("frag_max_damage".into(), num(self.frag_max_damage)),
            ("frag_min_damage".into(), num(self.frag_min_damage)),
            ("frag_radius".into(), num(self.frag_radius)),
            ("frag_fuse".into(), num(self.frag_fuse)),
            ("smoke_radius".into(), num(self.smoke_radius)),
            ("smoke_duration".into(), num(self.smoke_duration)),
            ("smoke_fuse".into(), num(self.smoke_fuse)),
            (
                "smoke_blind_duration".into(),
                num(self.smoke_blind_duration),
            ),
            ("fire_dps".into(), num(self.fire_dps)),
            ("burn_dps".into(), num(self.burn_dps)),
            ("fire_duration".into(), num(self.fire_duration)),
            ("burn_duration".into(), num(self.burn_duration)),
            ("fire_spread_radius".into(), num(self.fire_spread_radius)),
            ("spawn_invuln".into(), num(self.spawn_invuln)),
            ("respawn_delay".into(), num(self.respawn_delay)),
            (
                "tdm_weapon_lock_lives".into(),
                JsonValue::Number(f64::from(self.tdm_weapon_lock_lives)),
            ),
            ("regen_delay".into(), num(self.regen_delay)),
            ("regen_cap".into(), num(self.regen_cap)),
            ("pin_pull_time".into(), num(self.pin_pull_time)),
            ("min_throw_range".into(), num(self.min_throw_range)),
            ("max_throw_range".into(), num(self.max_throw_range)),
            ("stack_limit".into(), num(self.stack_limit)),
            ("frag_wood_radius".into(), num(self.frag_wood_radius)),
            ("frag_wood_damage".into(), num(self.frag_wood_damage)),
            ("fire_step_delay".into(), num(self.fire_step_delay)),
            ("fire_max_patches".into(), num(self.fire_max_patches)),
            ("fire_tick_interval".into(), num(self.fire_tick_interval)),
            ("pack1".into(), num(self.pack1)),
            ("pack2".into(), num(self.pack2)),
            ("pack3".into(), num(self.pack3)),
            ("burden".into(), num(self.burden)),
            ("reload_scale".into(), num(self.reload_scale)),
            ("air_scale".into(), num(self.air_scale)),
            ("ads_turn".into(), num(self.ads_turn)),
            ("friendly_bullet".into(), num(self.friendly_bullet)),
            ("friendly_melee".into(), num(self.friendly_melee)),
            ("friendly_throw".into(), num(self.friendly_throw)),
            ("streak_gold".into(), num(self.streak_gold)),
            ("ads_view".into(), num(self.ads_view)),
            ("slash_cooldown".into(), num(self.slash_cooldown)),
            ("slash_arc_deg".into(), num(self.slash_arc_deg)),
            (
                "carbine_starting_ammo".into(),
                num(self.carbine_starting_ammo),
            ),
            ("carbine_caliber".into(), num(self.carbine_caliber)),
            (
                "shotgun_starting_ammo".into(),
                num(self.shotgun_starting_ammo),
            ),
            ("shotgun_caliber".into(), num(self.shotgun_caliber)),
            (
                "crossbow_starting_ammo".into(),
                num(self.crossbow_starting_ammo),
            ),
            ("crossbow_caliber".into(), num(self.crossbow_caliber)),
            (
                "pistol_starting_ammo".into(),
                num(self.pistol_starting_ammo),
            ),
            ("pistol_caliber".into(), num(self.pistol_caliber)),
            ("rifle_starting_ammo".into(), num(self.rifle_starting_ammo)),
            ("rifle_caliber".into(), num(self.rifle_caliber)),
            (
                "catalog2_starting_ammo".into(),
                num(self.catalog2_starting_ammo),
            ),
            ("frost_starting_ammo".into(), num(self.frost_starting_ammo)),
            ("catalog2_caliber".into(), num(self.catalog2_caliber)),
            ("frost_caliber".into(), num(self.frost_caliber)),
            ("bandage_hp".into(), num(self.bandage_hp)),
            ("bandage_time".into(), num(self.bandage_time)),
            ("kit_time".into(), num(self.kit_time)),
            ("drink_time".into(), num(self.drink_time)),
            ("drink_duration".into(), num(self.drink_duration)),
            ("drink_rate".into(), num(self.drink_rate)),
            ("regen_rate".into(), num(self.regen_rate)),
            ("hit_merge_window".into(), num(self.hit_merge_window)),
            ("walk_speed".into(), num(self.walk_speed)),
            ("run_speed".into(), num(self.run_speed)),
            ("aim_walk_scale".into(), num(self.aim_walk_scale)),
            ("jump_speed".into(), num(self.jump_speed)),
            ("gravity".into(), num(self.gravity)),
            ("sound_walk_step".into(), num(self.sound_walk_step)),
            ("sound_run_step".into(), num(self.sound_run_step)),
            ("sound_jump_land".into(), num(self.sound_jump_land)),
            (
                "sound_grenade_bounce".into(),
                num(self.sound_grenade_bounce),
            ),
            ("sound_grenade".into(), num(self.sound_grenade)),
            ("sound_explosion".into(), num(self.sound_explosion)),
            ("sound_crate".into(), num(self.sound_crate)),
            (
                "sound_detour_penalty".into(),
                num(self.sound_detour_penalty),
            ),
            ("loss_low".into(), num(self.loss_low)),
            ("loss_tree".into(), num(self.loss_tree)),
            ("loss_glass".into(), num(self.loss_glass)),
            ("loss_door".into(), num(self.loss_door)),
            ("loss_wood".into(), num(self.loss_wood)),
            ("loss_stone".into(), num(self.loss_stone)),
            ("loss_shell".into(), num(self.loss_shell)),
            ("sound_speed".into(), num(self.sound_speed)),
            ("cp_target_score".into(), num(self.cp_target_score)),
            ("cp_score_rate".into(), num(self.cp_score_rate)),
            ("cp_zone_duration".into(), num(self.cp_zone_duration)),
            ("cp_zone_radius".into(), num(self.cp_zone_radius)),
            (
                "cp_start_gold".into(),
                JsonValue::Number(f64::from(self.cp_start_gold)),
            ),
            (
                "cp_kill_gold".into(),
                JsonValue::Number(f64::from(self.cp_kill_gold)),
            ),
            ("cp_zone_gold_rate".into(), num(self.cp_zone_gold_rate)),
            (
                "shop_price_pistol".into(),
                JsonValue::Number(f64::from(self.shop_price_pistol)),
            ),
            (
                "shop_price_dagger".into(),
                JsonValue::Number(f64::from(self.shop_price_dagger)),
            ),
            (
                "shop_price_spear".into(),
                JsonValue::Number(f64::from(self.shop_price_spear)),
            ),
            (
                "shop_price_smg".into(),
                JsonValue::Number(f64::from(self.shop_price_smg)),
            ),
            (
                "shop_price_shotgun".into(),
                JsonValue::Number(f64::from(self.shop_price_shotgun)),
            ),
            (
                "shop_price_crossbow".into(),
                JsonValue::Number(f64::from(self.shop_price_crossbow)),
            ),
            (
                "shop_price_carbine".into(),
                JsonValue::Number(f64::from(self.shop_price_carbine)),
            ),
            (
                "shop_price_sniper".into(),
                JsonValue::Number(f64::from(self.shop_price_sniper)),
            ),
            (
                "shop_price_armor_lv1".into(),
                JsonValue::Number(f64::from(self.shop_price_armor_lv1)),
            ),
            (
                "shop_price_armor_lv2".into(),
                JsonValue::Number(f64::from(self.shop_price_armor_lv2)),
            ),
            (
                "shop_price_armor_lv3".into(),
                JsonValue::Number(f64::from(self.shop_price_armor_lv3)),
            ),
            (
                "shop_price_frag".into(),
                JsonValue::Number(f64::from(self.shop_price_frag)),
            ),
            (
                "shop_price_smoke".into(),
                JsonValue::Number(f64::from(self.shop_price_smoke)),
            ),
            (
                "shop_price_incendiary".into(),
                JsonValue::Number(f64::from(self.shop_price_incendiary)),
            ),
            (
                "shop_price_ammo".into(),
                JsonValue::Number(f64::from(self.shop_price_ammo)),
            ),
        ])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BalanceField {
    AmmoStart9,
    AmmoStart556,
    AmmoStart762,
    AmmoStartShell,
    AmmoStartBolt,
    AmmoBox9,
    AmmoBox556,
    AmmoBox762,
    AmmoBoxShell,
    AmmoBoxBolt,
    BrakeRecoil,
    BrakeSpread,
    GripRecoil,
    GripSpread,
    MaxHp,
    WalkSpeed,
    RunSpeed,
    AimWalkScale,
    JumpSpeed,
    Gravity,
    SpawnInvuln,
    RespawnDelay,
    TdmWeaponLockLives,
    RegenDelay,
    RegenCap,
    PinPullTime,
    MinThrowRange,
    MaxThrowRange,
    StackLimit,
    FragWoodRadius,
    FragWoodDamage,
    FireStepDelay,
    FireMaxPatches,
    FireTickInterval,
    Pack1,
    Pack2,
    Pack3,
    Burden,
    ReloadScale,
    AirScale,
    AdsTurn,
    FriendlyBullet,
    FriendlyMelee,
    FriendlyThrow,
    StreakGold,
    AdsView,
    SlashCooldown,
    SlashArcDeg,
    CarbineStartingAmmo,
    CarbineCaliber,
    ShotgunStartingAmmo,
    ShotgunCaliber,
    CrossbowStartingAmmo,
    CrossbowCaliber,
    PistolStartingAmmo,
    PistolCaliber,
    RifleStartingAmmo,
    RifleCaliber,
    Catalog2StartingAmmo,
    FrostStartingAmmo,
    Catalog2Caliber,
    FrostCaliber,
    BandageHp,
    BandageTime,
    KitTime,
    DrinkTime,
    DrinkDuration,
    DrinkRate,
    RegenRate,
    HitMergeWindow,
    SoundWalkStep,
    SoundRunStep,
    SoundJumpLand,
    SoundDetourPenalty,
    LossLow,
    LossTree,
    LossGlass,
    LossDoor,
    LossWood,
    LossStone,
    LossShell,
    SoundSpeed,
    SoundGrenadeBounce,
    SoundGrenade,
    SoundExplosion,
    SoundCrate,
    ArmorBulletLv1,
    ArmorBulletLv2,
    ArmorBulletLv3,
    ArmorMeleeLv1,
    ArmorMeleeLv2,
    ArmorMeleeLv3,
    ArmorThrowLv1,
    ArmorThrowLv2,
    ArmorThrowLv3,
    ArmorDurabilityLv1,
    ArmorDurabilityLv2,
    ArmorDurabilityLv3,
    FragMaxDamage,
    FragMinDamage,
    FragRadius,
    FragFuse,
    SmokeRadius,
    SmokeDuration,
    SmokeFuse,
    SmokeBlindDuration,
    FireDps,
    BurnDps,
    FireDuration,
    BurnDuration,
    FireSpreadRadius,
    CpTargetScore,
    CpScoreRate,
    CpZoneDuration,
    CpZoneRadius,
    CpStartGold,
    CpKillGold,
    CpZoneGoldRate,
    ShopPricePistol,
    ShopPriceDagger,
    ShopPriceSpear,
    ShopPriceSmg,
    ShopPriceShotgun,
    ShopPriceCrossbow,
    ShopPriceCarbine,
    ShopPriceSniper,
    ShopPriceArmorLv1,
    ShopPriceArmorLv2,
    ShopPriceArmorLv3,
    ShopPriceFrag,
    ShopPriceSmoke,
    ShopPriceIncendiary,
    ShopPriceAmmo,
}

impl BalanceField {
    pub fn label(self, language: crate::localization::Language) -> &'static str {
        use BalanceField::*;
        let (en, zh) = match self {
            AmmoStart9 => ("AmmoStart9", "9mm初始备弹"),
            AmmoStart556 => ("AmmoStart556", "5.56初始备弹"),
            AmmoStart762 => ("AmmoStart762", "7.62初始备弹"),
            AmmoStartShell => ("AmmoStartShell", "霰弹初始备弹"),
            AmmoStartBolt => ("AmmoStartBolt", "弩箭初始备弹"),
            AmmoBox9 => ("AmmoBox9", "9mm每盒数量"),
            AmmoBox556 => ("AmmoBox556", "5.56每盒数量"),
            AmmoBox762 => ("AmmoBox762", "7.62每盒数量"),
            AmmoBoxShell => ("AmmoBoxShell", "霰弹每盒数量"),
            AmmoBoxBolt => ("AmmoBoxBolt", "弩箭每盒数量"),
            BrakeRecoil => ("BrakeRecoil", "制退器后坐倍率%"),
            BrakeSpread => ("BrakeSpread", "制退器散布倍率%"),
            GripRecoil => ("GripRecoil", "垂直握把后坐倍率%"),
            GripSpread => ("GripSpread", "垂直握把散布倍率%"),
            MaxHp => ("MAX HP", "对战最大生命"),
            WalkSpeed => ("WALK SPEED", "步行速度"),
            RunSpeed => ("RUN SPEED", "冲刺速度"),
            AimWalkScale => ("ADS MOVE X", "开镜移速倍率"),
            JumpSpeed => ("JUMP SPEED", "跳跃初速"),
            Gravity => ("GRAVITY", "重力加速度"),
            SpawnInvuln => ("SPAWN INVULN", "复活无敌(秒)"),
            RespawnDelay => ("RESPAWN TIME", "复活耗时(秒)"),
            TdmWeaponLockLives => ("WEAPON LOCK LIVES", "武器复用间隔(局)"),
            RegenDelay => ("REGEN DELAY", "脱战回血(秒)"),
            RegenCap => ("REGEN_CAP", "回血上限%"),
            PinPullTime => ("PIN_PULL_TIME", "拔栓秒"),
            MinThrowRange => ("MIN_THROW_RANGE", "最短投距"),
            MaxThrowRange => ("MAX_THROW_RANGE", "最远投距"),
            StackLimit => ("STACK_LIMIT", "投掷堆叠"),
            FragWoodRadius => ("FRAG_WOOD_RADIUS", "拆木半径"),
            FragWoodDamage => ("FRAG_WOOD_DAMAGE", "拆木伤害单位"),
            FireStepDelay => ("FIRE_STEP_DELAY", "扩散间隔"),
            FireMaxPatches => ("FIRE_MAX_PATCHES", "最大火格"),
            FireTickInterval => ("FIRE_TICK_INTERVAL", "灼伤间隔"),
            Pack1 => ("PACK1", "一级增容"),
            Pack2 => ("PACK2", "二级增容"),
            Pack3 => ("PACK3", "三级增容"),
            Burden => ("BURDEN", "满载减速%"),
            ReloadScale => ("RELOAD_SCALE", "换弹移速倍率"),
            AirScale => ("AIR_SCALE", "空中散布倍率"),
            AdsTurn => ("ADS_TURN", "瞄准转速倍率"),
            FriendlyBullet => ("FRIENDLY_BULLET", "弹丸友伤%"),
            FriendlyMelee => ("FRIENDLY_MELEE", "近战友伤%"),
            FriendlyThrow => ("FRIENDLY_THROW", "投掷友伤%"),
            StreakGold => ("STREAK_GOLD", "占点每连杀加金"),
            AdsView => ("ADS_VIEW", "开镜视野倍率"),
            SlashCooldown => ("SLASH_COOLDOWN", "挥砍冷却秒"),
            SlashArcDeg => ("SLASH_ARC_DEG", "挥砍角度"),
            CarbineStartingAmmo => ("CARBINE_STARTING_AMMO", "初始备弹"),
            CarbineCaliber => ("CARBINE_CALIBER", "口径0九1步2狙3霰4弩"),
            ShotgunStartingAmmo => ("SHOTGUN_STARTING_AMMO", "初始备弹"),
            ShotgunCaliber => ("SHOTGUN_CALIBER", "口径0九1步2狙3霰4弩"),
            CrossbowStartingAmmo => ("CROSSBOW_STARTING_AMMO", "初始备弹"),
            CrossbowCaliber => ("CROSSBOW_CALIBER", "口径0九1步2狙3霰4弩"),
            PistolStartingAmmo => ("PISTOL_STARTING_AMMO", "初始备弹"),
            PistolCaliber => ("PISTOL_CALIBER", "口径0九1步2狙3霰4弩"),
            RifleStartingAmmo => ("RIFLE_STARTING_AMMO", "初始备弹"),
            RifleCaliber => ("RIFLE_CALIBER", "口径0九1步2狙3霰4弩"),
            Catalog2StartingAmmo => ("CATALOG2_STARTING_AMMO", "初始备弹"),
            FrostStartingAmmo => ("FROST_STARTING_AMMO", "初始备弹"),
            Catalog2Caliber => ("CATALOG2_CALIBER", "口径0九1步2狙3霰4弩"),
            FrostCaliber => ("FROST_CALIBER", "口径0九1步2狙3霰4弩5马"),
            BandageHp => ("BANDAGE_HP", "绷带回血"),
            BandageTime => ("BANDAGE_TIME", "绷带秒数"),
            KitTime => ("KIT_TIME", "急救秒数"),
            DrinkTime => ("DRINK_TIME", "饮用秒数"),
            DrinkDuration => ("DRINK_DURATION", "饮料持续秒数"),
            DrinkRate => ("DRINK_RATE", "饮料每秒回血"),
            RegenRate => ("REGEN RATE", "回血速率/秒"),
            HitMergeWindow => ("HIT MERGE S", "同帧合并(秒)"),
            SoundWalkStep => ("WALK SOUND", "步行脚步半径"),
            SoundRunStep => ("RUN SOUND", "奔跑脚步半径"),
            SoundJumpLand => ("JUMP SOUND", "跳跃落地半径"),
            SoundDetourPenalty => ("WALL PENALTY", "绕墙衰减系数"),
            LossLow => ("LOW LOSS", "矮掩体损耗"),
            LossTree => ("TREE LOSS", "树干损耗"),
            LossGlass => ("GLASS LOSS", "玻璃损耗"),
            LossDoor => ("DOOR LOSS", "关门损耗"),
            LossWood => ("WOOD LOSS", "高木墙损耗"),
            LossStone => ("STONE LOSS", "石墙损耗"),
            LossShell => ("SHELL LOSS", "隔音墙损耗"),
            SoundSpeed => ("SOUND SPEED", "声波传播速度"),
            SoundGrenadeBounce => ("BOUNCE SND", "碰撞弹跳半径"),
            SoundGrenade => ("THROW SOUND", "投掷发声半径"),
            SoundExplosion => ("FRAG SOUND", "破片巨响半径"),
            SoundCrate => ("CRATE SOUND", "空投开启半径"),
            ArmorBulletLv1 => ("LV1 BULLET %", "一级甲枪械减伤%"),
            ArmorBulletLv2 => ("LV2 BULLET %", "二级甲枪械减伤%"),
            ArmorBulletLv3 => ("LV3 BULLET %", "三级甲枪械减伤%"),
            ArmorMeleeLv1 => ("LV1 MELEE %", "一级甲冷兵器减伤%"),
            ArmorMeleeLv2 => ("LV2 MELEE %", "二级甲冷兵器减伤%"),
            ArmorMeleeLv3 => ("LV3 MELEE %", "三级甲冷兵器减伤%"),
            ArmorThrowLv1 => ("LV1 THROW %", "一级甲投掷减伤%"),
            ArmorThrowLv2 => ("LV2 THROW %", "二级甲投掷减伤%"),
            ArmorThrowLv3 => ("LV3 THROW %", "三级甲投掷减伤%"),
            ArmorDurabilityLv1 => ("LV1 HP", "一级甲耐久点数"),
            ArmorDurabilityLv2 => ("LV2 HP", "二级甲耐久点数"),
            ArmorDurabilityLv3 => ("LV3 HP", "三级甲耐久点数"),
            FragMaxDamage => ("FRAG MAX DMG", "破片中心伤害"),
            FragMinDamage => ("FRAG MIN DMG", "破片边缘伤害"),
            FragRadius => ("FRAG RADIUS", "破片杀伤半径"),
            FragFuse => ("FRAG FUSE S", "破片引信(秒)"),
            SmokeRadius => ("SMOKE RADIUS", "烟雾扩散半径"),
            SmokeDuration => ("SMOKE TIME S", "烟雾持续(秒)"),
            SmokeFuse => ("SMOKE FUSE S", "烟雾引信(秒)"),
            SmokeBlindDuration => ("EXIT BLIND S", "出烟致盲(秒)"),
            FireDps => ("FIRE DPS", "火区每秒伤害"),
            BurnDps => ("BURN DPS", "灼烧每秒伤害"),
            FireDuration => ("FIRE TIME S", "火区持续(秒)"),
            BurnDuration => ("BURN TIME S", "余焰持续(秒)"),
            FireSpreadRadius => ("FIRE RADIUS", "火区覆盖半径"),
            CpTargetScore => ("TARGET SCORE", "目标积分上限"),
            CpScoreRate => ("SCORE / SEC", "占点积分/秒"),
            CpZoneDuration => ("ZONE TIME S", "区域存在(秒)"),
            CpZoneRadius => ("ZONE RADIUS", "区域覆盖半径"),
            CpStartGold => ("START GOLD", "初始金币"),
            CpKillGold => ("KILL GOLD", "击杀奖励金币"),
            CpZoneGoldRate => ("ZONE GOLD/S", "区域内金币/秒"),
            ShopPricePistol => ("PISTOL $", "手枪价格"),
            ShopPriceDagger => ("DAGGER $", "匕首价格"),
            ShopPriceSpear => ("SPEAR $", "长矛价格"),
            ShopPriceSmg => ("SMG $", "冲锋枪价格"),
            ShopPriceShotgun => ("SHOTGUN $", "霰弹枪价格"),
            ShopPriceCrossbow => ("CROSSBOW $", "十字弩价格"),
            ShopPriceCarbine => ("RIFLE $", "步枪价格"),
            ShopPriceSniper => ("SNIPER $", "狙击枪价格"),
            ShopPriceArmorLv1 => ("LV1 ARMOR $", "一级甲价格"),
            ShopPriceArmorLv2 => ("LV2 ARMOR $", "二级甲价格"),
            ShopPriceArmorLv3 => ("LV3 ARMOR $", "三级甲价格"),
            ShopPriceFrag => ("FRAG $", "破片雷价格"),
            ShopPriceSmoke => ("SMOKE $", "烟雾弹价格"),
            ShopPriceIncendiary => ("FIREBOMB $", "燃烧弹价格"),
            ShopPriceAmmo => ("AMMO PACK $", "弹药补给价格"),
        };
        language.text(en, zh)
    }

    pub fn limits(self) -> (f32, f32, f32) {
        use BalanceField::*;
        match self {
            WalkSpeed => (20.0, 260.0, 4.0),
            RunSpeed => (30.0, 360.0, 4.0),
            AimWalkScale => (0.1, 1.0, 0.05),
            JumpSpeed => (40.0, 300.0, 5.0),
            Gravity => (80.0, 1000.0, 10.0),
            SpawnInvuln => (0.0, 10.0, 0.25),
            RespawnDelay | RegenDelay => (0.5, 30.0, 0.5),
            TdmWeaponLockLives => (0.0, 4.0, 1.0),
            RegenCap => (1.0, 100.0, 1.0),
            PinPullTime => (0.01, 5.0, 0.01),
            MinThrowRange => (1.0, 100.0, 1.0),
            MaxThrowRange => (100.0, 600.0, 5.0),
            StackLimit => (1.0, 20.0, 1.0),
            FragWoodRadius => (0.0, 240.0, 1.0),
            FragWoodDamage => (0.0, 65500.0, 10.0),
            FireStepDelay => (0.005, 2.0, 0.005),
            FireMaxPatches => (1.0, 128.0, 1.0),
            FireTickInterval => (0.05, 2.0, 0.05),
            Pack1 => (0.0, 500.0, 5.0),
            Pack2 => (0.0, 500.0, 5.0),
            Pack3 => (0.0, 500.0, 5.0),
            Burden => (0.0, 90.0, 1.0),
            ReloadScale => (0.1, 1.0, 0.05),
            AirScale => (0.0, 5.0, 0.1),
            AdsTurn => (0.1, 3.0, 0.1),
            FriendlyBullet => (0.0, 100.0, 5.0),
            FriendlyMelee => (0.0, 100.0, 5.0),
            FriendlyThrow => (0.0, 100.0, 5.0),
            StreakGold => (0.0, 1000.0, 1.0),
            AdsView => (0.1, 3.0, 0.1),
            SlashCooldown => (0.13, 3.0, 0.01),
            SlashArcDeg => (1.0, 360.0, 1.0),
            CarbineStartingAmmo => (0.0, 300.0, 1.0),
            CarbineCaliber => (0.0, 4.0, 1.0),
            ShotgunStartingAmmo => (0.0, 300.0, 1.0),
            ShotgunCaliber => (0.0, 4.0, 1.0),
            CrossbowStartingAmmo => (0.0, 300.0, 1.0),
            CrossbowCaliber => (0.0, 4.0, 1.0),
            PistolStartingAmmo => (0.0, 300.0, 1.0),
            PistolCaliber => (0.0, 4.0, 1.0),
            RifleStartingAmmo => (0.0, 300.0, 1.0),
            RifleCaliber => (0.0, 4.0, 1.0),
            Catalog2StartingAmmo => (0.0, 300.0, 1.0),
            FrostStartingAmmo => (0.0, 300.0, 1.0),
            Catalog2Caliber => (0.0, 4.0, 1.0),
            FrostCaliber => (0.0, 5.0, 1.0),
            BandageHp => (1., 100., 1.),
            BandageTime => (1., 15., 1.),
            KitTime => (1., 15., 1.),
            DrinkTime => (1., 15., 1.),
            DrinkDuration => (1., 120., 1.),
            DrinkRate => (1., 10., 1.),
            RegenRate => (0.0, 10.0, 0.1),
            HitMergeWindow => (0.0, 0.25, 0.005),
            SoundWalkStep | SoundRunStep | SoundJumpLand | SoundGrenadeBounce | SoundCrate => {
                (0.0, 1200.0, 15.0)
            }
            SoundGrenade => (0.0, 1600.0, 20.0),
            SoundExplosion => (0.0, 2400.0, 25.0),
            SoundDetourPenalty => (0.0, 2.0, 0.05),
            LossLow => (0., 600., 5.),
            LossTree => (0., 600., 5.),
            LossGlass => (0., 600., 5.),
            LossDoor => (0., 600., 5.),
            LossWood => (0., 600., 5.),
            LossStone => (0., 600., 5.),
            LossShell => (0., 600., 5.),
            SoundSpeed => (60.0, 2400.0, 20.0),
            ArmorBulletLv1 | ArmorBulletLv2 | ArmorBulletLv3 | ArmorMeleeLv1 | ArmorMeleeLv2
            | ArmorMeleeLv3 | ArmorThrowLv1 | ArmorThrowLv2 | ArmorThrowLv3 => (0.0, 100.0, 1.0),
            AmmoStart9 => (0., 90., 1.),
            AmmoStart556 => (0., 90., 1.),
            AmmoStart762 => (0., 45., 1.),
            AmmoStartShell => (0., 24., 1.),
            AmmoStartBolt => (0., 18., 1.),
            AmmoBox9 => (1., 90., 1.),
            AmmoBox556 => (1., 90., 1.),
            AmmoBox762 => (1., 45., 1.),
            AmmoBoxShell => (1., 24., 1.),
            AmmoBoxBolt => (1., 18., 1.),
            BrakeRecoil => (40., 150., 1.),
            BrakeSpread => (40., 150., 1.),
            GripRecoil => (40., 150., 1.),
            GripSpread => (40., 150., 1.),
            MaxHp => (1., 655., 1.),
            ArmorDurabilityLv1 | ArmorDurabilityLv2 | ArmorDurabilityLv3 => (0.0, 655.0, 1.0),
            FragMaxDamage => (0.5, 100.0, 0.5),
            FragMinDamage => (0.0, 100.0, 0.5),
            FragRadius => (8.0, 400.0, 4.0),
            FragFuse => (0.3, 10.0, 0.1),
            SmokeRadius => (12.0, 300.0, 4.0),
            SmokeDuration => (1.0, 60.0, 0.5),
            SmokeFuse => (0.2, 10.0, 0.1),
            SmokeBlindDuration => (0.0, 3.0, 0.05),
            FireDps => (0.1, 30.0, 0.25),
            BurnDps => (0.0, 20.0, 0.15),
            FireDuration => (0.5, 30.0, 0.5),
            BurnDuration => (0.2, 20.0, 0.5),
            FireSpreadRadius => (12.0, 240.0, 4.0),
            CpTargetScore => (20.0, 1000.0, 10.0),
            CpScoreRate => (0.2, 20.0, 0.2),
            CpZoneDuration => (15.0, 300.0, 10.0),
            CpZoneRadius => (32.0, 180.0, 4.0),
            CpStartGold => (0.0, 2000.0, 20.0),
            CpKillGold => (0.0, 1000.0, 10.0),
            CpZoneGoldRate => (0.0, 100.0, 1.0),
            ShopPricePistol | ShopPriceDagger | ShopPriceSpear | ShopPriceSmg
            | ShopPriceShotgun | ShopPriceCrossbow | ShopPriceCarbine | ShopPriceSniper
            | ShopPriceArmorLv1 | ShopPriceArmorLv2 | ShopPriceArmorLv3 | ShopPriceFrag
            | ShopPriceSmoke | ShopPriceIncendiary | ShopPriceAmmo => (0.0, 2000.0, 10.0),
        }
    }

    pub fn get(self, b: &CombatBalance) -> f32 {
        use BalanceField::*;
        match self {
            AmmoStart9 => b.ammo_start_9 as f32,
            AmmoStart556 => b.ammo_start_556 as f32,
            AmmoStart762 => b.ammo_start_762 as f32,
            AmmoStartShell => b.ammo_start_shell as f32,
            AmmoStartBolt => b.ammo_start_bolt as f32,
            AmmoBox9 => b.ammo_box_9 as f32,
            AmmoBox556 => b.ammo_box_556 as f32,
            AmmoBox762 => b.ammo_box_762 as f32,
            AmmoBoxShell => b.ammo_box_shell as f32,
            AmmoBoxBolt => b.ammo_box_bolt as f32,
            BrakeRecoil => b.brake_recoil as f32,
            BrakeSpread => b.brake_spread as f32,
            GripRecoil => b.grip_recoil as f32,
            GripSpread => b.grip_spread as f32,
            MaxHp => b.max_hp,
            WalkSpeed => b.walk_speed,
            RunSpeed => b.run_speed,
            AimWalkScale => b.aim_walk_scale,
            JumpSpeed => b.jump_speed,
            Gravity => b.gravity,
            SpawnInvuln => b.spawn_invuln,
            RespawnDelay => b.respawn_delay,
            TdmWeaponLockLives => f32::from(b.tdm_weapon_lock_lives),
            RegenDelay => b.regen_delay,
            RegenCap => b.regen_cap,
            PinPullTime => b.pin_pull_time,
            MinThrowRange => b.min_throw_range,
            MaxThrowRange => b.max_throw_range,
            StackLimit => b.stack_limit,
            FragWoodRadius => b.frag_wood_radius,
            FragWoodDamage => b.frag_wood_damage,
            FireStepDelay => b.fire_step_delay,
            FireMaxPatches => b.fire_max_patches,
            FireTickInterval => b.fire_tick_interval,
            Pack1 => b.pack1,
            Pack2 => b.pack2,
            Pack3 => b.pack3,
            Burden => b.burden,
            ReloadScale => b.reload_scale,
            AirScale => b.air_scale,
            AdsTurn => b.ads_turn,
            FriendlyBullet => b.friendly_bullet,
            FriendlyMelee => b.friendly_melee,
            FriendlyThrow => b.friendly_throw,
            StreakGold => b.streak_gold,
            AdsView => b.ads_view,
            SlashCooldown => b.slash_cooldown,
            SlashArcDeg => b.slash_arc_deg,
            CarbineStartingAmmo => b.carbine_starting_ammo,
            CarbineCaliber => b.carbine_caliber,
            ShotgunStartingAmmo => b.shotgun_starting_ammo,
            ShotgunCaliber => b.shotgun_caliber,
            CrossbowStartingAmmo => b.crossbow_starting_ammo,
            CrossbowCaliber => b.crossbow_caliber,
            PistolStartingAmmo => b.pistol_starting_ammo,
            PistolCaliber => b.pistol_caliber,
            RifleStartingAmmo => b.rifle_starting_ammo,
            RifleCaliber => b.rifle_caliber,
            Catalog2StartingAmmo => b.catalog2_starting_ammo,
            FrostStartingAmmo => b.frost_starting_ammo,
            Catalog2Caliber => b.catalog2_caliber,
            FrostCaliber => b.frost_caliber,
            BandageHp => b.bandage_hp,
            BandageTime => b.bandage_time,
            KitTime => b.kit_time,
            DrinkTime => b.drink_time,
            DrinkDuration => b.drink_duration,
            DrinkRate => b.drink_rate,
            RegenRate => b.regen_rate,
            HitMergeWindow => b.hit_merge_window,
            SoundWalkStep => b.sound_walk_step,
            SoundRunStep => b.sound_run_step,
            SoundJumpLand => b.sound_jump_land,
            SoundDetourPenalty => b.sound_detour_penalty,
            LossLow => b.loss_low,
            LossTree => b.loss_tree,
            LossGlass => b.loss_glass,
            LossDoor => b.loss_door,
            LossWood => b.loss_wood,
            LossStone => b.loss_stone,
            LossShell => b.loss_shell,
            SoundSpeed => b.sound_speed,
            SoundGrenadeBounce => b.sound_grenade_bounce,
            SoundGrenade => b.sound_grenade,
            SoundExplosion => b.sound_explosion,
            SoundCrate => b.sound_crate,
            ArmorBulletLv1 => b.armor_bullet_reduction_pct[1] as f32,
            ArmorBulletLv2 => b.armor_bullet_reduction_pct[2] as f32,
            ArmorBulletLv3 => b.armor_bullet_reduction_pct[3] as f32,
            ArmorMeleeLv1 => b.armor_melee_reduction_pct[1] as f32,
            ArmorMeleeLv2 => b.armor_melee_reduction_pct[2] as f32,
            ArmorMeleeLv3 => b.armor_melee_reduction_pct[3] as f32,
            ArmorThrowLv1 => b.armor_throwable_reduction_pct[1] as f32,
            ArmorThrowLv2 => b.armor_throwable_reduction_pct[2] as f32,
            ArmorThrowLv3 => b.armor_throwable_reduction_pct[3] as f32,
            ArmorDurabilityLv1 => b.armor_durability_points[1] as f32,
            ArmorDurabilityLv2 => b.armor_durability_points[2] as f32,
            ArmorDurabilityLv3 => b.armor_durability_points[3] as f32,
            FragMaxDamage => b.frag_max_damage,
            FragMinDamage => b.frag_min_damage,
            FragRadius => b.frag_radius,
            FragFuse => b.frag_fuse,
            SmokeRadius => b.smoke_radius,
            SmokeDuration => b.smoke_duration,
            SmokeFuse => b.smoke_fuse,
            SmokeBlindDuration => b.smoke_blind_duration,
            FireDps => b.fire_dps,
            BurnDps => b.burn_dps,
            FireDuration => b.fire_duration,
            BurnDuration => b.burn_duration,
            FireSpreadRadius => b.fire_spread_radius,
            CpTargetScore => b.cp_target_score,
            CpScoreRate => b.cp_score_rate,
            CpZoneDuration => b.cp_zone_duration,
            CpZoneRadius => b.cp_zone_radius,
            CpStartGold => b.cp_start_gold as f32,
            CpKillGold => b.cp_kill_gold as f32,
            CpZoneGoldRate => b.cp_zone_gold_rate,
            ShopPricePistol => b.shop_price_pistol as f32,
            ShopPriceDagger => b.shop_price_dagger as f32,
            ShopPriceSpear => b.shop_price_spear as f32,
            ShopPriceSmg => b.shop_price_smg as f32,
            ShopPriceShotgun => b.shop_price_shotgun as f32,
            ShopPriceCrossbow => b.shop_price_crossbow as f32,
            ShopPriceCarbine => b.shop_price_carbine as f32,
            ShopPriceSniper => b.shop_price_sniper as f32,
            ShopPriceArmorLv1 => b.shop_price_armor_lv1 as f32,
            ShopPriceArmorLv2 => b.shop_price_armor_lv2 as f32,
            ShopPriceArmorLv3 => b.shop_price_armor_lv3 as f32,
            ShopPriceFrag => b.shop_price_frag as f32,
            ShopPriceSmoke => b.shop_price_smoke as f32,
            ShopPriceIncendiary => b.shop_price_incendiary as f32,
            ShopPriceAmmo => b.shop_price_ammo as f32,
        }
    }

    pub fn set(self, b: &mut CombatBalance, value: f32) {
        use BalanceField::*;
        let (min, max, _) = self.limits();
        let v = value.clamp(min, max);
        match self {
            AmmoStart9 => b.ammo_start_9 = v.round() as u16,
            AmmoStart556 => b.ammo_start_556 = v.round() as u16,
            AmmoStart762 => b.ammo_start_762 = v.round() as u16,
            AmmoStartShell => b.ammo_start_shell = v.round() as u16,
            AmmoStartBolt => b.ammo_start_bolt = v.round() as u16,
            AmmoBox9 => b.ammo_box_9 = v.round() as u16,
            AmmoBox556 => b.ammo_box_556 = v.round() as u16,
            AmmoBox762 => b.ammo_box_762 = v.round() as u16,
            AmmoBoxShell => b.ammo_box_shell = v.round() as u16,
            AmmoBoxBolt => b.ammo_box_bolt = v.round() as u16,
            BrakeRecoil => b.brake_recoil = v.round() as u16,
            BrakeSpread => b.brake_spread = v.round() as u16,
            GripRecoil => b.grip_recoil = v.round() as u16,
            GripSpread => b.grip_spread = v.round() as u16,
            MaxHp => b.max_hp = (v * 100.).round() / 100.,
            WalkSpeed => b.walk_speed = v,
            RunSpeed => b.run_speed = v,
            AimWalkScale => b.aim_walk_scale = v,
            JumpSpeed => b.jump_speed = v,
            Gravity => b.gravity = v,
            SpawnInvuln => b.spawn_invuln = v,
            RespawnDelay => b.respawn_delay = v,
            TdmWeaponLockLives => b.tdm_weapon_lock_lives = v.round() as u8,
            RegenDelay => b.regen_delay = v,
            RegenCap => b.regen_cap = v,
            PinPullTime => b.pin_pull_time = v,
            MinThrowRange => b.min_throw_range = v,
            MaxThrowRange => b.max_throw_range = v,
            StackLimit => b.stack_limit = v.round(),
            FragWoodRadius => b.frag_wood_radius = v,
            FragWoodDamage => b.frag_wood_damage = v.round(),
            FireStepDelay => b.fire_step_delay = v,
            FireMaxPatches => b.fire_max_patches = v.round(),
            FireTickInterval => b.fire_tick_interval = v,
            Pack1 => b.pack1 = v.round(),
            Pack2 => b.pack2 = v.round(),
            Pack3 => b.pack3 = v.round(),
            Burden => b.burden = v,
            ReloadScale => b.reload_scale = v,
            AirScale => b.air_scale = v,
            AdsTurn => b.ads_turn = v,
            FriendlyBullet => b.friendly_bullet = v,
            FriendlyMelee => b.friendly_melee = v,
            FriendlyThrow => b.friendly_throw = v,
            StreakGold => b.streak_gold = v.round(),
            AdsView => b.ads_view = v,
            SlashCooldown => b.slash_cooldown = v,
            SlashArcDeg => b.slash_arc_deg = v,
            CarbineStartingAmmo => b.carbine_starting_ammo = v.round(),
            CarbineCaliber => b.carbine_caliber = v.round(),
            ShotgunStartingAmmo => b.shotgun_starting_ammo = v.round(),
            ShotgunCaliber => b.shotgun_caliber = v.round(),
            CrossbowStartingAmmo => b.crossbow_starting_ammo = v.round(),
            CrossbowCaliber => b.crossbow_caliber = v.round(),
            PistolStartingAmmo => b.pistol_starting_ammo = v.round(),
            PistolCaliber => b.pistol_caliber = v.round(),
            RifleStartingAmmo => b.rifle_starting_ammo = v.round(),
            RifleCaliber => b.rifle_caliber = v.round(),
            Catalog2StartingAmmo => b.catalog2_starting_ammo = v.round(),
            FrostStartingAmmo => b.frost_starting_ammo = v.round(),
            Catalog2Caliber => b.catalog2_caliber = v.round(),
            FrostCaliber => b.frost_caliber = v.round(),
            BandageHp => b.bandage_hp = v,
            BandageTime => b.bandage_time = v,
            KitTime => b.kit_time = v,
            DrinkTime => b.drink_time = v,
            DrinkDuration => b.drink_duration = v,
            DrinkRate => b.drink_rate = v,
            RegenRate => b.regen_rate = v,
            HitMergeWindow => b.hit_merge_window = v,
            SoundWalkStep => b.sound_walk_step = v,
            SoundRunStep => b.sound_run_step = v,
            SoundJumpLand => b.sound_jump_land = v,
            SoundDetourPenalty => b.sound_detour_penalty = v,
            LossLow => b.loss_low = v,
            LossTree => b.loss_tree = v,
            LossGlass => b.loss_glass = v,
            LossDoor => b.loss_door = v,
            LossWood => b.loss_wood = v,
            LossStone => b.loss_stone = v,
            LossShell => b.loss_shell = v,
            SoundSpeed => b.sound_speed = v,
            SoundGrenadeBounce => b.sound_grenade_bounce = v,
            SoundGrenade => b.sound_grenade = v,
            SoundExplosion => b.sound_explosion = v,
            SoundCrate => b.sound_crate = v,
            ArmorBulletLv1 => b.armor_bullet_reduction_pct[1] = v.round() as u32,
            ArmorBulletLv2 => b.armor_bullet_reduction_pct[2] = v.round() as u32,
            ArmorBulletLv3 => b.armor_bullet_reduction_pct[3] = v.round() as u32,
            ArmorMeleeLv1 => b.armor_melee_reduction_pct[1] = v.round() as u32,
            ArmorMeleeLv2 => b.armor_melee_reduction_pct[2] = v.round() as u32,
            ArmorMeleeLv3 => b.armor_melee_reduction_pct[3] = v.round() as u32,
            ArmorThrowLv1 => b.armor_throwable_reduction_pct[1] = v.round() as u32,
            ArmorThrowLv2 => b.armor_throwable_reduction_pct[2] = v.round() as u32,
            ArmorThrowLv3 => b.armor_throwable_reduction_pct[3] = v.round() as u32,
            ArmorDurabilityLv1 => b.armor_durability_points[1] = v.round() as u32,
            ArmorDurabilityLv2 => b.armor_durability_points[2] = v.round() as u32,
            ArmorDurabilityLv3 => b.armor_durability_points[3] = v.round() as u32,
            FragMaxDamage => b.frag_max_damage = v,
            FragMinDamage => b.frag_min_damage = v,
            FragRadius => b.frag_radius = v,
            FragFuse => b.frag_fuse = v,
            SmokeRadius => b.smoke_radius = v,
            SmokeDuration => b.smoke_duration = v,
            SmokeFuse => b.smoke_fuse = v,
            SmokeBlindDuration => b.smoke_blind_duration = v,
            FireDps => b.fire_dps = v,
            BurnDps => b.burn_dps = v,
            FireDuration => b.fire_duration = v,
            BurnDuration => b.burn_duration = v,
            FireSpreadRadius => b.fire_spread_radius = v,
            CpTargetScore => b.cp_target_score = v,
            CpScoreRate => b.cp_score_rate = v,
            CpZoneDuration => b.cp_zone_duration = v,
            CpZoneRadius => b.cp_zone_radius = v,
            CpStartGold => b.cp_start_gold = v.round() as u32,
            CpKillGold => b.cp_kill_gold = v.round() as u32,
            CpZoneGoldRate => b.cp_zone_gold_rate = v,
            ShopPricePistol => b.shop_price_pistol = v.round() as u32,
            ShopPriceDagger => b.shop_price_dagger = v.round() as u32,
            ShopPriceSpear => b.shop_price_spear = v.round() as u32,
            ShopPriceSmg => b.shop_price_smg = v.round() as u32,
            ShopPriceShotgun => b.shop_price_shotgun = v.round() as u32,
            ShopPriceCrossbow => b.shop_price_crossbow = v.round() as u32,
            ShopPriceCarbine => b.shop_price_carbine = v.round() as u32,
            ShopPriceSniper => b.shop_price_sniper = v.round() as u32,
            ShopPriceArmorLv1 => b.shop_price_armor_lv1 = v.round() as u32,
            ShopPriceArmorLv2 => b.shop_price_armor_lv2 = v.round() as u32,
            ShopPriceArmorLv3 => b.shop_price_armor_lv3 = v.round() as u32,
            ShopPriceFrag => b.shop_price_frag = v.round() as u32,
            ShopPriceSmoke => b.shop_price_smoke = v.round() as u32,
            ShopPriceIncendiary => b.shop_price_incendiary = v.round() as u32,
            ShopPriceAmmo => b.shop_price_ammo = v.round() as u32,
        }
    }
}

impl CombatBalance {
    pub fn regen_limit(&self) -> f32 {
        self.max_hp * self.regen_cap / 100.
    }
}
fn store() -> &'static RwLock<CombatBalance> {
    static BALANCE: OnceLock<RwLock<CombatBalance>> = OnceLock::new();
    #[cfg(test)]
    {
        BALANCE.get_or_init(|| RwLock::new(CombatBalance::default()))
    }
    #[cfg(not(test))]
    {
        BALANCE.get_or_init(|| RwLock::new(CombatBalance::load()))
    }
}

pub fn combat_balance() -> CombatBalance {
    if let Some(b) = crate::profile::current(|p| p.combat) {
        return b;
    }
    *store()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn set_combat_balance(balance: CombatBalance) {
    let mut guard = store()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *guard = balance;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combat_balance_json_roundtrip_and_field_accessors() {
        let mut bal = CombatBalance::default();
        BalanceField::WalkSpeed.set(&mut bal, 92.0);
        BalanceField::SoundWalkStep.set(&mut bal, 45.0);
        BalanceField::SoundDetourPenalty.set(&mut bal, 0.4);
        BalanceField::ArmorThrowLv2.set(&mut bal, 25.0);
        // Out-of-bounds input should clamp to limits.
        BalanceField::Gravity.set(&mut bal, 99999.0);
        assert_eq!(BalanceField::Gravity.get(&bal), 1000.0);

        let json = bal.to_json().to_pretty_string();
        let parsed_val = JsonValue::parse(&json).expect("valid balance json");
        let mut reloaded = CombatBalance::default();
        reloaded.apply_json(&parsed_val);

        assert_eq!(reloaded.walk_speed, 92.0);
        assert_eq!(reloaded.sound_walk_step, 45.0);
        assert!((reloaded.sound_detour_penalty - 0.4).abs() < 1e-5);
        assert_eq!(reloaded.armor_throwable_reduction_pct[2], 25);
        assert_eq!(reloaded.gravity, 1000.0);
    }
}
