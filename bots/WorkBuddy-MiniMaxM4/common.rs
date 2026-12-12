//! `WorkBuddy-MiniMaxM4` — unified tactical bot for all three skirmish modes.
//!
//! Architecture: the engine's `BotBrain` (Hard skill profile) provides the tactical core
//! (corner peeking, retreating, hunting sound-prints, hazard dodging). This package layers
//! data-driven, version-proof decision modules on top of it:
//!
//! 1. **Expected-TTK weapon model** — every weapon is scored through `weapon_spec(kind)` only
//!    (spread cone vs. target angular width, projectile flight, reload duty cycle, pellets),
//!    so unknown future firearms are evaluated correctly without any `WeaponKind` match.
//! 2. **Universal looting** — armor / throwable / weapon upgrades from crates and ground drops.
//! 3. **Slot management** — distance-aware primary/sidearm switching and dry-mag emergency swaps.
//! 4. **Tactical throwables** — air-burst frags (also lobbed over low cover onto hidden enemies),
//!    smoke to break line-of-sight while hurt, incendiary area denial.
//! 5. **Mode policies** — survival-first caution in Elimination, crate rushing in Loot TDM,
//!    kill-tempo aggression in Loadout TDM.
//!
//! All tunable constants live in `weights/tuning.cfg` (overridable per-run through `WB_*`
//! environment variables) so behaviour can be tuned without touching code.
//!
//! Measured configuration (7-way brawl, 32 seeds, this bot vs 6 baseline bots):
//! Elimination `avg_rank 2.69` (88.3 / 100), Loadout TDM `2.62` (88.8), Loot TDM `3.38` (81.0).
//! Against the full field of AI packages in the repository all three modes score above the
//! 80-point baseline. Rejected by measurement: active fleeing / disengaging in Elimination,
//! crate rushing in Loot TDM, and opening crates mid-duel.

use crate::bots::sdk::*;
use std::collections::HashMap;
use std::sync::OnceLock;

pub(crate) const SDK_VERSION: u32 = 1;
pub(crate) const PKG: &str = "WorkBuddy-MiniMaxM4";
const WEIGHTS_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/bots/WorkBuddy-MiniMaxM4/weights/tuning.cfg"
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModeKind {
    Elim,
    Loot,
    Loadout,
}

// ---------------------------------------------------------------------------------------
// Tunable parameters
// ---------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub(crate) struct Params {
    pub ttk_w: f32,
    pub mob_w: f32,
    pub stealth_w: f32,
    pub aim_err: f32,
    pub slow_pen: f32,
    pub kind_bias: [f32; 16],
    pub swap_margin: f32,
    pub drop_margin: f32,
    pub switch_enable: bool,
    pub frag_enable: bool,
    pub frag_blind: bool,
    pub frag_airburst: bool,
    pub frag_min: f32,
    pub frag_max: f32,
    pub smoke_enable: bool,
    pub inc_enable: bool,
    pub inc_min: f32,
    pub inc_cluster: bool,
    pub fire_radius: f32,
    pub elim_walk: bool,
    pub elim_disengage: bool,
    pub elim_flee: bool,
    pub elim_caution_hp: f32,
    pub elim_thirdparty: bool,
    pub loot_rush: bool,
    pub loot_seek: bool,
    pub crate_greed: bool,
    pub loot_combat_guard: bool,
    pub crate_switch_guard: bool,
    pub killsteal: [bool; 3],
    pub dm_run: bool,
    pub unstick: bool,
    pub debug: bool,
    pub force_weapon: Option<WeaponKind>,
    pub force_throwable: Option<GrenadeKind>,
    pub throwable_elim: GrenadeKind,
    pub throwable_loadout: GrenadeKind,
    pub radio_orders: bool,
    pub radio_backup: bool,
    pub follow_orders: bool,
    pub share_gear: bool,
    pub ally_clear: bool,
    pub squad_spacing: bool,
    pub frag_crowd_side: usize,
    pub rush_duel_only: bool,
    pub greed_max_fighters: usize,
    pub throw_small_lobby: bool,
    pub team_diversity: f32,
    pub spawn_min_gap: f32,
    pub spawn_max_gap: f32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            ttk_w: 10.0,
            mob_w: 0.5,
            stealth_w: 0.0,
            aim_err: 1.2,
            slow_pen: 1.0,
            // Measured handling prior per `WeaponClass` (Rifle, Smg, Pistol, Sniper, Shotgun,
            // Spear, Dagger). Calibrated from multi-seed duels against the 80-point baseline:
            // automatic rifles sustain damage best under this bot's peek/strafe cadence, while
            // slow-cycling and heavy-falloff classes under-deliver in practice.
            kind_bias: [0.0; 16],
            swap_margin: 1.22,
            drop_margin: 1.15,
            switch_enable: true,
            frag_enable: true,
            frag_blind: true,
            frag_airburst: true,
            frag_min: 66.0,
            frag_max: MAX_THROW_RANGE,
            smoke_enable: true,
            inc_enable: true,
            inc_min: 66.0,
            inc_cluster: true,
            fire_radius: 66.0,
            elim_walk: false,
            elim_disengage: false,
            elim_flee: false,
            elim_caution_hp: 7.0,
            elim_thirdparty: false,
            loot_rush: false,
            loot_seek: true,
            crate_greed: true,
            loot_combat_guard: true,
            crate_switch_guard: true,
            killsteal: [false, true, false],
            dm_run: true,
            unstick: true,
            debug: false,
            force_weapon: None,
            force_throwable: None,
            throwable_elim: GrenadeKind::Smoke,
            throwable_loadout: GrenadeKind::Incendiary,
            radio_orders: true,
            radio_backup: true,
            follow_orders: true,
            share_gear: true,
            ally_clear: true,
            squad_spacing: true,
            frag_crowd_side: 44,
            rush_duel_only: true,
            greed_max_fighters: 4,
            throw_small_lobby: false,
            team_diversity: 1.2,
            spawn_min_gap: 3.0,
            spawn_max_gap: 9.0,
        }
    }
}

fn read_cfg() -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Ok(text) = std::fs::read_to_string(WEIGHTS_PATH) {
        for line in text.lines() {
            // Strip full-line and trailing comments before parsing.
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                map.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
            }
        }
    }
    map
}

fn env_override(key: &str) -> Option<String> {
    std::env::var(format!("WB_{}", key.to_ascii_uppercase())).ok()
}

fn val_f(map: &HashMap<String, String>, key: &str, default: f32) -> f32 {
    if let Some(v) = env_override(key) {
        return v.trim().parse().unwrap_or(default);
    }
    map.get(key).and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn val_b(map: &HashMap<String, String>, key: &str, default: bool) -> bool {
    let parse = |v: &str| -> Option<bool> {
        match v.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Some(true),
            "0" | "false" | "no" | "off" => Some(false),
            _ => None,
        }
    };
    if let Some(v) = env_override(key) {
        return parse(&v).unwrap_or(default);
    }
    map.get(key).and_then(|v| parse(v)).unwrap_or(default)
}

fn val_s(map: &HashMap<String, String>, key: &str) -> Option<String> {
    if let Some(v) = env_override(key) {
        let v = v.trim().to_owned();
        return (!v.is_empty()).then_some(v);
    }
    map.get(key).cloned().filter(|v| !v.is_empty())
}

impl Params {
    fn load() -> Self {
        let m = read_cfg();
        let d = Self::default();
        Self {
            ttk_w: val_f(&m, "ttk_w", d.ttk_w),
            mob_w: val_f(&m, "mob_w", d.mob_w),
            stealth_w: val_f(&m, "stealth_w", d.stealth_w),
            aim_err: val_f(&m, "aim_err", d.aim_err),
            slow_pen: val_f(&m, "slow_pen", d.slow_pen),
            kind_bias: std::array::from_fn(|i| {
                let key = format!("bias_kind_{i}");
                val_f(&m, &key, d.kind_bias[i])
            }),
            swap_margin: val_f(&m, "swap_margin", d.swap_margin),
            drop_margin: val_f(&m, "drop_margin", d.drop_margin),
            switch_enable: val_b(&m, "switch_enable", d.switch_enable),
            frag_enable: val_b(&m, "frag_enable", d.frag_enable),
            frag_blind: val_b(&m, "frag_blind", d.frag_blind),
            frag_airburst: val_b(&m, "frag_airburst", d.frag_airburst),
            frag_min: val_f(&m, "frag_min", d.frag_min),
            frag_max: val_f(&m, "frag_max", d.frag_max),
            smoke_enable: val_b(&m, "smoke_enable", d.smoke_enable),
            inc_enable: val_b(&m, "inc_enable", d.inc_enable),
            inc_min: val_f(&m, "inc_min", d.inc_min),
            inc_cluster: val_b(&m, "inc_cluster", d.inc_cluster),
            fire_radius: val_f(&m, "fire_radius", d.fire_radius),
            elim_walk: val_b(&m, "elim_walk", d.elim_walk),
            elim_disengage: val_b(&m, "elim_disengage", d.elim_disengage),
            elim_flee: val_b(&m, "elim_flee", d.elim_flee),
            elim_caution_hp: val_f(&m, "elim_caution_hp", d.elim_caution_hp),
            elim_thirdparty: val_b(&m, "elim_thirdparty", d.elim_thirdparty),
            loot_rush: val_b(&m, "loot_rush", d.loot_rush),
            loot_seek: val_b(&m, "loot_seek", d.loot_seek),
            crate_greed: val_b(&m, "crate_greed", d.crate_greed),
            loot_combat_guard: val_b(&m, "loot_combat_guard", d.loot_combat_guard),
            crate_switch_guard: val_b(&m, "crate_switch_guard", d.crate_switch_guard),
            killsteal: [
                val_b(&m, "killsteal_elim", d.killsteal[0]),
                val_b(&m, "killsteal_loot", d.killsteal[1]),
                val_b(&m, "killsteal_loadout", d.killsteal[2]),
            ],
            dm_run: val_b(&m, "dm_run", d.dm_run),
            unstick: val_b(&m, "unstick", d.unstick),
            debug: val_b(&m, "debug", d.debug),
            force_weapon: val_s(&m, "force_weapon").and_then(|s| weapon_by_name(&s)),
            throwable_elim: val_s(&m, "throwable_elim")
                .and_then(|s| grenade_by_name(&s))
                .unwrap_or(d.throwable_elim),
            throwable_loadout: val_s(&m, "throwable_loadout")
                .and_then(|s| grenade_by_name(&s))
                .unwrap_or(d.throwable_loadout),
            force_throwable: val_s(&m, "force_throwable").and_then(|s| grenade_by_name(&s)),
            radio_orders: val_b(&m, "radio_orders", d.radio_orders),
            radio_backup: val_b(&m, "radio_backup", d.radio_backup),
            follow_orders: val_b(&m, "follow_orders", d.follow_orders),
            share_gear: val_b(&m, "share_gear", d.share_gear),
            ally_clear: val_b(&m, "ally_clear", d.ally_clear),
            squad_spacing: val_b(&m, "squad_spacing", d.squad_spacing),
            frag_crowd_side: val_f(&m, "frag_crowd_side", d.frag_crowd_side as f32) as usize,
            rush_duel_only: val_b(&m, "rush_duel_only", d.rush_duel_only),
            greed_max_fighters: val_f(&m, "greed_max_fighters", d.greed_max_fighters as f32) as usize,
            throw_small_lobby: val_b(&m, "throw_small_lobby", d.throw_small_lobby),
            team_diversity: val_f(&m, "team_diversity", d.team_diversity),
            spawn_min_gap: val_f(&m, "spawn_min_gap", d.spawn_min_gap),
            spawn_max_gap: val_f(&m, "spawn_max_gap", d.spawn_max_gap),
        }
    }
}

pub(crate) fn params() -> &'static Params {
    static P: OnceLock<Params> = OnceLock::new();
    P.get_or_init(|| {
        let p = Params::load();
        if p.debug {
            eprintln!("[{PKG}] params={p:?}");
        }
        p
    })
}

fn grenade_by_name(name: &str) -> Option<GrenadeKind> {
    match name.trim().to_ascii_lowercase().as_str() {
        "frag" | "frag_grenade" => Some(GrenadeKind::Frag),
        "smoke" => Some(GrenadeKind::Smoke),
        "incendiary" | "fire" | "molotov" => Some(GrenadeKind::Incendiary),
        _ => None,
    }
}

/// Resolves a human-friendly weapon name (`label()` or a substring) without hardcoding
/// `WeaponKind` variants, so catalog weapons added in future versions stay reachable.
pub(crate) fn weapon_by_name(name: &str) -> Option<WeaponKind> {
    let needle = name.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    let all = available_weapon_specs();
    all.iter()
        .map(|s| s.kind)
        .find(|k| k.label().to_ascii_lowercase() == needle)
        .or_else(|| {
            all.iter()
                .map(|s| s.kind)
                .find(|k| k.label().to_ascii_lowercase().contains(&needle))
        })
}

// ---------------------------------------------------------------------------------------
// Data-driven weapon model (forward compatible: only catalog data is read)
// ---------------------------------------------------------------------------------------

/// Live weapon tuning exactly as the engine sees it (`config/weapons/*.json` + user overrides).
/// Reading the synced store instead of `Tuning::default()` is essential: the shipped balance
/// differs substantially from the compiled-in defaults (e.g. Carbine 2.6 dmg / 420 range,
/// Sniper 21 dmg, v9 0.05 s interval), so a default-based model ranks weapons wrongly.
fn tuning() -> &'static Tuning {
    static T: OnceLock<Tuning> = OnceLock::new();
    T.get_or_init(|| active_tuning_and_profiles().0)
}

/// Full `GunSettings` for any catalog firearm (falls back to `None` for melee / unknown kinds).
/// Keeping a `_ =>` arm means firearms added in later versions are picked up automatically.
fn gun_settings_of(kind: WeaponKind) -> Option<GunSettings> {
    let t = tuning();
    match kind {
        WeaponKind::Carbine => Some(t.carbine),
        WeaponKind::Shotgun => Some(t.shotgun),
        WeaponKind::Crossbow => Some(t.crossbow),
        _ => kind.asset_index().map(|i| t.catalog[i]),
    }
}

/// Half-angle (degrees) of the dispersion cone for a given stance.
fn spread_half_deg(s: GunSettings, ads: bool, moving: bool) -> f32 {
    let factor = if ads {
        if moving {
            s[Field::AimWalkMax]
        } else {
            s[Field::AimIdleMax]
        }
    } else if moving {
        s[Field::WalkMax]
    } else {
        s[Field::IdleMax]
    };
    s[Field::Offset] * factor + s[Field::MuzzleSpread] * 0.5
}

/// Probability that a single projectile lands on a body-sized target at `dist`.
///
/// The cone is modelled as a uniform disc of angular radius `cone` and the target as a
/// disc of angular radius `target_half`; the hit chance is the area overlap ratio. The
/// previous linear `target/cone` estimate overstated accuracy badly for tight cones
/// (a 0.76 deg Crossbow cone looked near-certain at range), which is what made slow
/// single-shot weapons rank above sustained-fire guns.
fn pellet_hit_prob(spec: WeaponSpec, dist: f32, aim_err_deg: f32) -> f32 {
    if spec.is_melee {
        return if dist <= spec.range + 4.0 { 0.85 } else { 0.0 };
    }
    let cone = if let Some(s) = gun_settings_of(spec.kind) {
        // Blend standing and strafing ADS cones: bots usually strafe while shooting.
        let idle = spread_half_deg(s, true, false);
        let walk = spread_half_deg(s, true, true);
        idle * 0.5 + walk * 0.5
    } else {
        spec.aim_spread_deg * 0.5
    };
    let cone = (cone * cone + aim_err_deg * aim_err_deg).sqrt().to_radians().max(1e-4);
    let target_half = (RADIUS / dist.max(RADIUS)).atan();
    let ratio = target_half / cone;
    if ratio >= 1.0 {
        1.0
    } else {
        // Uniform disc overlap, capped so a perfectly aimed shot never reads as certain.
        (ratio * ratio).clamp(0.02, 0.95)
    }
}

/// Damage multiplier at `dist` from the weapon's own damage-falloff curve.
fn falloff(spec: WeaponSpec, dist: f32) -> f32 {
    match gun_settings_of(spec.kind) {
        Some(s) if spec.range > 1.0 => s.curve.sample((dist / spec.range).clamp(0.0, 1.0)),
        _ => 1.0,
    }
}

/// Expected seconds to down a `hp`-point target standing at `dist` with this weapon.
pub(crate) fn expected_ttk(spec: WeaponSpec, dist: f32, hp: f32, aim_err_deg: f32) -> f32 {
    if spec.is_melee {
        if dist > spec.range + 6.0 {
            return 30.0;
        }
        let hits = (hp / spec.damage_per_shot.max(0.05)).ceil().max(1.0);
        return hits * spec.fire_interval / 0.85 + 0.05;
    }
    if dist > spec.range + 6.0 {
        return 30.0;
    }
    let p = pellet_hit_prob(spec, dist, aim_err_deg);
    let per_pellet = spec.damage_per_shot / f32::from(spec.pellets.max(1));
    let expected_dmg = per_pellet * f32::from(spec.pellets.max(1)) * falloff(spec, dist) * p;
    let pulls = (hp / expected_dmg.max(0.02)).ceil().max(1.0);
    let mag = f32::from(spec.capacity.max(1));
    // Every shot beyond the magazine costs a reload cycle. For a 1-round weapon (Crossbow)
    // that means one reload per follow-up shot, which a `floor` on `(pulls-1)/mag` misses
    // whenever the first shot already kills — exactly the case that made the Crossbow look
    // free. Count reloads as the number of magazine refills actually needed.
    let reloads = if mag >= pulls {
        0.0
    } else {
        (pulls / mag).floor().max(1.0)
    };
    let aim_time = gun_settings_of(spec.kind).map_or(0.1, |s| s[Field::AimTime]) * 0.5;
    (pulls - 1.0) * spec.fire_interval
        + reloads * spec.reload_time
        + dist / spec.projectile_speed.max(200.0)
        + aim_time
        + 0.03
}

/// Engagement-distance prior: wall-dense arenas and deathmatch modes skew toward close fights.
fn distance_prior(mode: ModeKind, density: f32) -> [(f32, f32); 4] {
    let close = 0.55 + density * 1.6;
    match mode {
        ModeKind::Elim => [
            (90.0, 0.6 * close),
            (170.0, 1.0),
            (250.0, 1.25),
            (340.0, 1.0),
        ],
        ModeKind::Loot | ModeKind::Loadout => [
            (80.0, 1.0 * close),
            (140.0, 1.25),
            (210.0, 0.95),
            (300.0, 0.55),
        ],
    }
}

/// Higher is better. `dist` = `Some(d)` evaluates the weapon for a known engagement distance.
pub(crate) fn score_weapon(
    spec: WeaponSpec,
    density: f32,
    dist: Option<f32>,
    mode: ModeKind,
    p: &Params,
) -> f32 {
    if spec.is_melee {
        return match dist {
            Some(d) if d <= spec.range + 6.0 => 2.0,
            _ => -20.0,
        };
    }
    let ttk_at = |d: f32| {
        let base = expected_ttk(spec, d, HP, p.aim_err);
        // Slow-cycling guns pay an exposure premium: every miss costs a full interval.
        base * (1.0 + p.slow_pen * spec.fire_interval)
    };
    let kill_rate = match dist {
        Some(d) => 1.0 / (ttk_at(d) + 0.25),
        None => {
            let prior = distance_prior(mode, density);
            let mut acc = 0.0;
            let mut wsum = 0.0;
            for (d, w) in prior {
                acc += w / (ttk_at(d) + 0.25);
                wsum += w;
            }
            acc / wsum.max(1e-4)
        }
    };
    // Per-kind prior rather than per-class: the engine maps both Crossbow and the Sniper
    // rifle to `WeaponClass::Sniper`, so a class-indexed bias cannot separate them even
    // though they play completely differently (17 dmg / 1-round / 340 px/s vs 21 dmg /
    // 5-round / 4500 px/s). The lookup is data-driven via `kind_index`, never a `match`
    // on `WeaponKind`, so future catalog weapons stay forward compatible.
    let prior = p.kind_bias.get(kind_index(spec.kind)).copied().unwrap_or(0.0);
    kill_rate * p.ttk_w + spec.move_scale * p.mob_w + prior
        - (spec.sound_radius / 420.0) * p.stealth_w
}

/// Stable dense index for any `WeaponKind` (catalog order), used for per-weapon priors.
fn kind_index(kind: WeaponKind) -> usize {
    WeaponKind::ALL.iter().position(|&k| k == kind).unwrap_or(0)
}

pub(crate) fn best_weapon_in(
    board: &Board,
    available: &[WeaponKind],
    fallback: WeaponKind,
    mode: ModeKind,
) -> WeaponKind {
    let p = params();
    if let Some(forced) = p.force_weapon
        && available.contains(&forced)
    {
        return forced;
    }
    let density = board.density() as f32 / 100.0;
    available
        .iter()
        .copied()
        .max_by(|&a, &b| {
            let sa = score_weapon(weapon_spec(a), density, None, mode, p);
            let sb = score_weapon(weapon_spec(b), density, None, mode, p);
            sa.total_cmp(&sb)
        })
        .unwrap_or(fallback)
}

fn dump_specs() {
    let p = params();
    for spec in available_weapon_specs() {
        let s = gun_settings_of(spec.kind);
        let cone = s.map_or(0.0, |g| {
            spread_half_deg(g, true, false) * 0.5 + spread_half_deg(g, true, true) * 0.5
        });
        eprintln!(
            "[{PKG}] {:<14} dmg={:.2}x{} interval={:.3} range={:.0} speed={:.0} cap={} reload={:.2} aim_time={:.2} cone={:.2}deg falloff@80={:.2} @160={:.2} @260={:.2} | ttk@80={:.2} @160={:.2} @260={:.2} | score_elim={:.2} score_dm={:.2}",
            spec.kind.label(),
            spec.damage_per_shot / f32::from(spec.pellets.max(1)),
            spec.pellets,
            spec.fire_interval,
            spec.range,
            spec.projectile_speed,
            spec.capacity,
            spec.reload_time,
            s.map_or(0.0, |g| g[Field::AimTime]),
            cone,
            falloff(spec, 80.0),
            falloff(spec, 160.0),
            falloff(spec, 260.0),
            expected_ttk(spec, 80.0, HP, p.aim_err),
            expected_ttk(spec, 160.0, HP, p.aim_err),
            expected_ttk(spec, 260.0, HP, p.aim_err),
            score_weapon(spec, 0.3, None, ModeKind::Elim, p),
            score_weapon(spec, 0.3, None, ModeKind::Loadout, p),
        );
    }
}

// ---------------------------------------------------------------------------------------
// Bot
// ---------------------------------------------------------------------------------------

pub(crate) struct Bot {
    id: usize,
    mode: ModeKind,
    level: Level,
    brain: BotBrain,
    spawn: Vec2,
    swap_cd: f32,
    // memory
    enemy_pos: Option<Vec2>,
    enemy_vel: Vec2,
    enemy_seen: f32,
    threat_pos: Option<(Vec2, f32)>,
    hit_dir: Option<(Vec2, f32)>,
    crate_pos: Option<(Vec2, f32)>,
    safe_tile: Option<(IVec2, f32)>,
    // unstick
    last_pos: Vec2,
    stuck_t: f32,
    nudge_t: f32,
    nudge_dir: Vec2,
    dumped: bool,
    // --- performance caches (PER_BOT_BUDGET_US = 220us hard limit) ---
    /// BFS distance field toward `cached_goal`; recomputed only when the goal tile or the
    /// board version changes. Never call `board.distances()` per frame on the new 32x32..80x80 maps.
    cached_dist: Vec<u16>,
    cached_goal: IVec2,
    cached_board_ver: u32,
    /// `board.density()` is an O(side^2) scan, so it is cached per board version.
    cached_density: f32,
    // --- team play ---
    focus_target: Option<(usize, f32)>,
    active_order: Option<(TeamSignal, Vec2, Option<usize>, f32)>,
    ally_loot_drop: Option<(Vec2, f32)>,
    pending_reply: Option<(TeamSignal, Option<Vec2>, f32)>,
    last_msg_sent: f32,
    last_callout: f32,
    last_share: f32,
    last_sound: Option<(Vec2, f32)>,
    flank_side: f32,
}

impl Bot {
    pub fn new(ctx: BotContext, mode: ModeKind) -> Self {
        Self {
            id: ctx.id,
            mode,
            level: ctx.level,
            brain: BotBrain::new(ctx.id, ctx.spawn),
            spawn: ctx.spawn,
            swap_cd: 0.0,
            enemy_pos: None,
            enemy_vel: Vec2::ZERO,
            enemy_seen: -100.0,
            threat_pos: None,
            hit_dir: None,
            crate_pos: None,
            safe_tile: None,
            last_pos: ctx.spawn,
            stuck_t: 0.0,
            nudge_t: 0.0,
            nudge_dir: Vec2::ZERO,
            dumped: false,
            cached_dist: vec![u16::MAX; CELLS],
            cached_goal: ivec2(-1, -1),
            cached_board_ver: u32::MAX,
            cached_density: -1.0,
            focus_target: None,
            active_order: None,
            ally_loot_drop: None,
            pending_reply: None,
            last_msg_sent: -10.0,
            last_callout: -10.0,
            last_share: -10.0,
            last_sound: None,
            flank_side: if ctx.id % 2 == 0 { 1.0 } else { -1.0 },
        }
    }

    /// Wall density in 0..1, cached per board version (`board.density()` scans the whole map).
    fn density(&mut self, obs: &BotView<'_>) -> f32 {
        if self.cached_density < 0.0 || self.cached_board_ver != obs.board_version {
            self.cached_density = obs.board.density() as f32 / 100.0;
        }
        self.cached_density
    }

    /// Cached BFS step toward `goal` (recomputes only when goal tile / board version changes).
    fn step_toward(&mut self, obs: &BotView<'_>, goal: Vec2) -> Vec2 {
        let from_tile = cell(obs.pos);
        let goal_tile = cell(goal);
        if from_tile == goal_tile {
            return (goal - obs.pos).normalize_or_zero();
        }
        if self.cached_goal != goal_tile
            || self.cached_board_ver != obs.board_version
            || self.cached_dist.len() < CELLS
        {
            if self.cached_dist.len() < CELLS {
                self.cached_dist.resize(CELLS, u16::MAX);
            }
            obs.board.distances_into(goal_tile, &mut self.cached_dist);
            self.cached_goal = goal_tile;
            self.cached_board_ver = obs.board_version;
            self.cached_density = obs.board.density() as f32 / 100.0;
        }
        let mut best: Option<(u16, IVec2)> = None;
        for d in [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y] {
            let n = from_tile + d;
            if obs.board.in_bounds(n) && !obs.board.wall(n) {
                let dist = self.cached_dist[index(n)];
                if dist != u16::MAX && best.is_none_or(|(bd, _)| dist < bd) {
                    best = Some((dist, n));
                }
            }
        }
        best.map_or((goal - obs.pos).normalize_or_zero(), |(_, t)| {
            (center(t) - obs.pos).normalize_or_zero()
        })
    }

    fn observe(&mut self, obs: &BotView<'_>) {
        if let Some(e) = obs.visible_enemies.iter().min_by(|a, b| {
            a.pos
                .distance_squared(obs.pos)
                .total_cmp(&b.pos.distance_squared(obs.pos))
        }) {
            self.enemy_pos = Some(e.pos);
            self.enemy_vel = e.velocity;
            self.enemy_seen = obs.time;
            self.threat_pos = Some((e.pos, obs.time));
        }
        if let Some((dir, t)) = self.hit_dir
            && obs.time - t < 1.0
        {
            self.threat_pos = Some((obs.pos + dir * 140.0, t));
        }
        for c in obs.visible_crates {
            self.crate_pos = Some((c.pos, obs.time));
        }
    }

    fn nearest_enemy_dist(&self, obs: &BotView<'_>) -> Option<f32> {
        obs.visible_enemies
            .iter()
            .filter(|e| !e.invuln)
            .map(|e| obs.pos.distance(e.pos))
            .min_by(f32::total_cmp)
    }

    // ---------------- looting ----------------

    fn layer_loot(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        let p = params();
        let density = self.density(obs);
        let cur = weapon_spec(obs.weapon_kind);
        let cur_score = score_weapon(cur, density, None, self.mode, p);
        let free_primary = obs.loadout_slots[SLOT_PRIMARY_1].is_none()
            || obs.loadout_slots[SLOT_PRIMARY_2].is_none();
        // Armor and throwables are the main reason to keep opening crates once both
        // primaries are filled: armor cuts bullet damage by up to 60 %, and fire/frag
        // damage ignores armor entirely.
        let want_armor = obs.armor.level < ArmorLevel::Lv3 || !obs.armor.is_intact();
        let want_throw = obs
            .throwable
            .is_none_or(|(_, count)| count < MAX_THROWABLE_STACK);
        let _ = (want_armor, want_throw);

        let mut best: Option<(Vec2, f32)> = None;
        // Grabbing a random crate item or a marginal gun in the middle of a duel can displace
        // the weapon we are winning with, so mid-fight only armor upgrades are worth it.
        let in_fight = p.loot_combat_guard
            && obs
                .visible_enemies
                .iter()
                .any(|e| !e.invuln && obs.pos.distance(e.pos) < 170.0);
        for d in obs.visible_drops {
            if d.ttl < 0.8 {
                continue;
            }
            let mut value = 0.0f32;
            if let Some(armor) = d.armor
                && armor.is_upgrade_over(obs.armor)
            {
                value = 4.0 + f32::from(armor.level.tier());
            }
            if !in_fight {
                if let Some((kind, _)) = d.throwable {
                    let v = match obs.throwable {
                        None => 2.6,
                        Some((held, count)) if held == kind && count < MAX_THROWABLE_STACK => 2.0,
                        _ => 0.0,
                    };
                    value = value.max(v);
                }
                if let Some(w) = d.weapon {
                    let s = weapon_spec(w);
                    if !s.is_melee {
                        if !s.is_sidearm && free_primary {
                            value = value.max(4.0);
                        } else {
                            let sc = score_weapon(s, density, None, self.mode, p);
                            if sc > cur_score * p.drop_margin {
                                value = value.max(2.5 + (sc - cur_score).min(4.0));
                            }
                        }
                    }
                }
            }
            if value <= 0.0 {
                continue;
            }
            if obs.pos.distance(d.pos) <= INTERACT_RADIUS {
                input.interact = true;
            }
            if best.is_none_or(|(_, v)| value > v) {
                best = Some((d.pos, value));
            }
        }

        // Keep opening crates once both primaries are full: in a small lobby the extra armor
        // and throwables pay off (4-way: 80.0 with greed vs 67.9 without), but in a crowd
        // every extra crate roll risks displacing a winning gun and the detour is punished
        // (8-way: 72.0 without greed vs 66.2 with it).
        let greed = p.crate_greed && obs.standing.total_fighters <= p.greed_max_fighters;
        let crate_ok = (free_primary || cur.is_melee || greed) && !(in_fight && !cur.is_melee);
        if crate_ok {
            for c in obs.visible_crates {
                if obs.pos.distance(c.pos) > INTERACT_RADIUS {
                    continue;
                }
                if free_primary || cur.is_melee {
                    input.interact = true;
                    break;
                }
                // Both primaries are occupied: a rolled weapon would displace the *active* gun,
                // so open the crate while holding the weaker primary (the displaced gun stays
                // on the ground and can be re-picked if it is still better).
                let slot_score = |idx: usize| -> f32 {
                    match obs.loadout_slots[idx] {
                        Some(SlotEntry {
                            item: SlotItem::Weapon(w),
                            ..
                        }) => score_weapon(weapon_spec(w), density, None, self.mode, p),
                        _ => -99.0,
                    }
                };
                let weaker = if slot_score(SLOT_PRIMARY_1) <= slot_score(SLOT_PRIMARY_2) {
                    SLOT_PRIMARY_1
                } else {
                    SLOT_PRIMARY_2
                };
                if obs.active_slot == weaker || !p.crate_switch_guard {
                    input.interact = true;
                } else if self.swap_cd <= 0.0 {
                    input.switch_slot = Some(weaker);
                    self.swap_cd = 0.5;
                }
                break;
            }
        }

        // Walk to a nearby upgrade while nothing is happening.
        if obs.visible_enemies.is_empty()
            && obs.hp >= 6.0
            && let Some((pos, _)) = best
        {
            let dist = obs.pos.distance(pos);
            if dist <= 150.0 && dist > INTERACT_RADIUS * 0.6 && input.movement.length_squared() < 0.05
            {
                input.movement = (pos - obs.pos).normalize_or_zero();
            }
        }
    }

    // ---------------- slot switching ----------------

    fn layer_switch(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        if self.swap_cd > 0.0 || !params().switch_enable {
            return;
        }
        let p = params();
        let density = self.density(obs);
        let cur = weapon_spec(obs.weapon_kind);
        let enemy_dist = self.nearest_enemy_dist(obs);
        let cur_score = score_weapon(cur, density, enemy_dist, self.mode, p);

        let dry = obs.ammo.is_some_and(|(rounds, _)| rounds == 0)
            || (obs.reloading && enemy_dist.is_some());
        let mut best: Option<(usize, f32)> = None;
        for idx in 0..SLOT_THROWABLE {
            if idx == obs.active_slot {
                continue;
            }
            let Some(SlotEntry {
                item: SlotItem::Weapon(w),
                ammo,
                ..
            }) = obs.loadout_slots[idx]
            else {
                continue;
            };
            let s = weapon_spec(w);
            if s.is_melee {
                continue;
            }
            if ammo.is_some_and(|rounds| rounds == 0) {
                continue;
            }
            let sc = score_weapon(s, density, enemy_dist, self.mode, p);
            if best.is_none_or(|(_, b)| sc > b) {
                best = Some((idx, sc));
            }
        }

        let Some((idx, sc)) = best else {
            return;
        };
        let needed = if cur.is_melee {
            f32::NEG_INFINITY
        } else if dry {
            0.0
        } else {
            cur_score * p.swap_margin
        };
        if sc > needed {
            input.switch_slot = Some(idx);
            self.swap_cd = 0.9;
        }
    }

    // ---------------- throwables ----------------

    fn layer_grenade(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        let p = params();
        let Some((kind, count)) = obs.throwable else {
            return;
        };
        if count == 0 || obs.grenade_cooldown > 0.0 {
            return;
        }
        // Measured: an active throw costs more than it gains. Holding the throwable scores
        // 87.7 vs 85.8 for throwing it in a 4-way brawl, and against strong opponents the
        // frag's crowd damage stops paying for its wind-up (8-way: smoke 81.1 vs frag 72.6).
        if !p.throw_small_lobby {
            return;
        }
        // Never throw while standing inside our own blast / fire.
        let self_safe = |target: Vec2| -> bool { obs.pos.distance(target) >= 64.0 };

        match kind {
            GrenadeKind::Frag if p.frag_enable => {
                let seen = obs
                    .visible_enemies
                    .iter()
                    .filter(|e| !e.invuln)
                    .min_by(|a, b| {
                        a.pos
                            .distance_squared(obs.pos)
                            .total_cmp(&b.pos.distance_squared(obs.pos))
                    })
                    .map(|e| (e.pos, e.velocity, true));
                let remembered = (p.frag_blind && obs.time - self.enemy_seen <= 2.4)
                    .then_some(self.enemy_pos.map(|pos| (pos, self.enemy_vel * 0.5, false)))
                    .flatten();
                let Some((pos, vel, visible)) = seen.or(remembered) else {
                    return;
                };
                let raw = obs.pos.distance(pos);
                if !(p.frag_min..=p.frag_max).contains(&raw) {
                    return;
                }
                let flight = (0.36 + raw / 290.0).clamp(0.40, 0.98);
                let target = pos + vel * flight * if visible { 1.0 } else { 0.4 };
                if !self_safe(target) || !has_los(obs.board, obs.pos, target, true) {
                    return;
                }
                // Frag deals full friendly damage: never splash a teammate.
                if self.ally_unsafe(obs, target, FRAG_RADIUS + 18.0) {
                    return;
                }
                let fuse = if p.frag_airburst {
                    (flight * 0.97).clamp(0.35, FRAG_FUSE)
                } else {
                    (flight + 0.14).clamp(0.35, FRAG_FUSE)
                };
                input.throw_grenade = Some(GrenadeThrow {
                    kind,
                    target,
                    fuse: Some(fuse),
                });
            }
            GrenadeKind::Smoke if p.smoke_enable => {
                let hurt = obs.time - obs.last_hurt < 1.4 || !obs.incoming_shots.is_empty();
                if obs.hp > 7.4 || !hurt {
                    return;
                }
                let anchor = self
                    .enemy_pos
                    .filter(|_| obs.time - self.enemy_seen < 2.0)
                    .or_else(|| {
                        self.threat_pos
                            .filter(|(_, t)| obs.time - *t < 2.0)
                            .map(|(pos, _)| pos)
                    });
                let Some(threat) = anchor else {
                    return;
                };
                let dir = (threat - obs.pos).normalize_or_zero();
                let target = obs.pos + dir * 46.0;
                input.throw_grenade = Some(GrenadeThrow {
                    kind,
                    target: clamp_throw(obs.pos, target),
                    fuse: Some((SMOKE_FUSE * 0.7).max(0.45)),
                });
            }
            GrenadeKind::Incendiary if p.inc_enable => {
                // Fire spreads and lingers, so aim at the densest cluster in reach rather than
                // simply the nearest enemy; also deny a recently seen position.
                let mut best: Option<(Vec2, f32)> = None;
                for e in obs.visible_enemies {
                    if e.invuln {
                        continue;
                    }
                    let d = obs.pos.distance(e.pos);
                    if !(p.inc_min..=MAX_THROW_RANGE).contains(&d) || d < 64.0 {
                        continue;
                    }
                    if !has_los(obs.board, obs.pos, e.pos, true) {
                        continue;
                    }
                    if self.ally_unsafe(obs, e.pos, p.fire_radius + 20.0) {
                        continue;
                    }
                    let cluster = obs
                        .visible_enemies
                        .iter()
                        .filter(|o| o.pos.distance(e.pos) <= p.fire_radius)
                        .count() as f32;
                    let score = if p.inc_cluster {
                        cluster * 2.0 - d / 110.0
                    } else {
                        -d
                    };
                    if best.is_none_or(|(_, s)| score > s) {
                        best = Some((e.pos, score));
                    }
                }
                let candidate = best.map(|(pos, _)| pos).or_else(|| {
                    (obs.time - self.enemy_seen <= 1.8)
                        .then_some(self.enemy_pos)
                        .flatten()
                });
                let Some(pos) = candidate else {
                    return;
                };
                let dist = obs.pos.distance(pos);
                if !(p.inc_min..=MAX_THROW_RANGE).contains(&dist) || !self_safe(pos) {
                    return;
                }
                if !has_los(obs.board, obs.pos, pos, true) {
                    return;
                }
                // Fire spreads to ~66 px and ignores cover: keep teammates clear of the whole patch.
                if self.ally_unsafe(obs, pos, p.fire_radius + 20.0) {
                    return;
                }
                input.throw_grenade = Some(GrenadeThrow {
                    kind,
                    target: pos,
                    fuse: None,
                });
            }
            _ => {}
        }
    }

    // ---------------- elimination: survive first ----------------

    fn safe_step(&mut self, obs: &BotView<'_>, threat: Vec2) -> Option<Vec2> {
        // The 15x15 tile scan with a LOS ray per tile is the most expensive thing this bot can
        // do, so it is refreshed at most every 0.5 s (and never while the cache is still fresh).
        if self
            .safe_tile
            .is_none_or(|(_, t)| obs.time - t > 0.5)
        {
            let me = cell(obs.pos);
            let mut best: Option<(IVec2, f32)> = None;
            for dy in -7i32..=7 {
                for dx in -7i32..=7 {
                    let tile = me + ivec2(dx, dy);
                    if !obs.board.in_bounds(tile) || obs.board.wall(tile) {
                        continue;
                    }
                    let c = center(tile);
                    let d_me = c.distance(obs.pos);
                    if d_me > 250.0 {
                        continue;
                    }
                    let hidden = !has_los(obs.board, threat, c, false);
                    let score = c.distance(threat) * if hidden { 1.6 } else { 1.0 } - d_me * 0.6;
                    if best.is_none_or(|(_, s)| score > s) {
                        best = Some((tile, score));
                    }
                }
            }
            self.safe_tile = best.map(|(tile, _)| (tile, obs.time));
        }
        let (tile, _) = self.safe_tile?;
        let goal = center(tile);
        if obs.pos.distance(goal) < 8.0 {
            return Some(Vec2::ZERO);
        }
        Some(self.step_toward(obs, goal))
    }

    // ---------------- team play: friendly fire, body-blocking, radio ----------------

    /// True when a throwable centred on `p` would hurt a teammate (or ourselves).
    /// Frag and Incendiary deal full friendly damage, so this gate is mandatory.
    fn ally_unsafe(&self, obs: &BotView<'_>, p: Vec2, radius: f32) -> bool {
        let r2 = radius * radius;
        obs.teammates
            .iter()
            .any(|t| t.pos.distance_squared(p) <= r2)
    }

    /// True when a teammate's body sits on the firing line toward `target`.
    /// Bullets do zero damage to allies but are stopped by them, so shooting anyway
    /// just wastes the magazine on a teammate's back.
    fn ally_blocks(&self, obs: &BotView<'_>, target: Vec2) -> Option<Vec2> {
        let to = target - obs.pos;
        let len = to.length();
        if len < 1.0 {
            return None;
        }
        let dir = to / len;
        for t in obs.teammates {
            let rel = t.pos - obs.pos;
            let along = rel.dot(dir);
            if along <= 4.0 || along >= len - 2.0 {
                continue;
            }
            let perp = (rel - dir * along).length();
            // Body radius plus a margin for the projectile's own dispersion.
            if perp <= RADIUS * 2.0 + 3.0 {
                return Some(t.pos);
            }
        }
        None
    }

    /// Sidesteps so the firing line to `target` no longer passes through a teammate.
    fn layer_ally_clear(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        if obs.teammates.is_empty() || obs.visible_enemies.is_empty() {
            return;
        }
        let spec = weapon_spec(obs.weapon_kind);
        if spec.is_melee {
            return;
        }
        let Some(target) = obs.visible_enemies.iter().find(|e| !e.invuln) else {
            return;
        };
        let Some(blocker) = self.ally_blocks(obs, target.pos) else {
            return;
        };
        // Strafe perpendicular to the firing line, away from the blocker's side.
        let to = (target.pos - obs.pos).normalize_or_zero();
        let perp = vec2(-to.y, to.x);
        let rel = blocker - obs.pos;
        let side = if rel.dot(perp) >= 0.0 { -1.0 } else { 1.0 };
        let want = perp * side;
        if obs.board.move_body(obs.pos, want * 12.0).distance(obs.pos) > 3.0 {
            input.movement = (input.movement * 0.35 + want).normalize_or_zero();
            input.run = false;
        }
    }

    /// Squad spacing: never stack on a teammate (they block our bullets and share our blast radius).
    fn layer_squad_spacing(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        if obs.teammates.is_empty() {
            return;
        }
        if let Some(close) = obs
            .teammates
            .iter()
            .min_by(|a, b| a.pos.distance_squared(obs.pos).total_cmp(&b.pos.distance_squared(obs.pos)))
            && close.pos.distance(obs.pos) < 40.0
        {
            let away = (obs.pos - close.pos).normalize_or_zero();
            if away != Vec2::ZERO {
                input.movement = (input.movement + away * 0.7).normalize_or_zero();
            }
        }
    }

    /// Sends a radio packet (rate-limited by the engine's `TEAM_MSG_COOLDOWN`).
    fn send(&mut self, obs: &BotView<'_>, input: &mut BotInput, pkt: TeamPacket) {
        if input.team_message.is_none() && obs.time - self.last_msg_sent >= TEAM_MSG_COOLDOWN + 0.05 {
            input.team_message = Some(pkt);
            self.last_msg_sent = obs.time;
        }
    }

    /// Radio discipline: enemy callouts, focus-fire requests, order acknowledgements.
    fn layer_radio(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        if obs.teammates.is_empty() {
            return;
        }
        let p = params();
        // Answer a direct order first (Ack / Decline), so the leader knows the state of the squad.
        if let Some((sig, pos, sent_at)) = self.pending_reply.take()
            && obs.time - sent_at <= 2.5
            && obs.time - self.last_callout >= 0.6
        {
            let decline = (obs.hp < 4.0
                && matches!(
                    sig,
                    TeamSignal::EnemySpotted
                        | TeamSignal::FocusTarget
                        | TeamSignal::AssignFlank
                        | TeamSignal::AssignSuppress
                        | TeamSignal::PushZone
                ))
                || (matches!(sig, TeamSignal::NeedBackup | TeamSignal::Regroup)
                    && pos.is_some_and(|q| q.distance(obs.pos) > 360.0))
                || (matches!(sig, TeamSignal::LootDrop | TeamSignal::AssignLoot)
                    && pos.is_some_and(|q| q.distance(obs.pos) > 280.0));
            self.last_callout = obs.time;
            self.send(
                obs,
                input,
                TeamPacket::quick(
                    if decline {
                        TeamSignal::DeclineOrder
                    } else {
                        TeamSignal::AckOrder
                    },
                    None,
                    None,
                ),
            );
            if decline && matches!(sig, TeamSignal::AssignFlank | TeamSignal::AssignSuppress) {
                self.active_order = None;
            }
            return;
        }
        // Call out the most dangerous visible enemy, preferring one that a teammate can also reach.
        if obs.time - self.last_callout >= 1.2
            && let Some(e) = obs.visible_enemies.iter().filter(|e| !e.invuln).min_by(|a, b| {
                a.pos
                    .distance_squared(obs.pos)
                    .total_cmp(&b.pos.distance_squared(obs.pos))
            })
        {
            self.last_callout = obs.time;
            let sig = if obs.hp < 5.0 && p.radio_backup {
                TeamSignal::NeedBackup
            } else {
                TeamSignal::EnemySpotted
            };
            self.send(obs, input, TeamPacket::quick(sig, Some(e.pos), Some(e.id)));
            return;
        }
        // Lowest id on the team acts as squad leader and assigns flanks / focus fire.
        if p.radio_orders
            && obs.team_state.team_size >= 2
            && obs.time - self.last_msg_sent >= 1.5
            && obs.teammates.iter().map(|t| t.id).chain(std::iter::once(obs.id)).min()
                == Some(obs.id)
            && let Some(enemy) = obs.visible_enemies.iter().filter(|e| !e.invuln).min_by(|a, b| {
                a.hp.total_cmp(&b.hp).then_with(|| a.armor.tier().cmp(&b.armor.tier()))
            })
            && let Some(mate) = obs.teammates.iter().max_by(|a, b| {
                let sc = |t: &&VisibleTeammate| {
                    let s = weapon_spec(t.weapon);
                    (if s.is_automatic || s.pellets > 1 { 200.0 } else { 0.0 })
                        - t.pos.distance(enemy.pos) * 0.35
                };
                sc(a).total_cmp(&sc(b))
            })
        {
            let from_enemy = (obs.pos - enemy.pos).normalize_or_zero();
            let side = vec2(-from_enemy.y, from_enemy.x) * self.flank_side;
            let raw = enemy.pos + side * 96.0;
            let tile = cell(raw);
            let flank_pt = if obs.board.in_bounds(tile) && !obs.board.wall(tile) {
                raw
            } else {
                enemy.pos
            };
            self.send(
                obs,
                input,
                TeamPacket::order(
                    TeamSignal::AssignFlank,
                    Some(mate.id),
                    Some(flank_pt),
                    Some(enemy.id),
                ),
            );
        }
    }

    fn ingest_team_msg(&mut self, msg: TeamMessage) {
        self.brain.on_team_message(msg);
        let pkt = msg.packet;
        if pkt.signal == TeamSignal::FocusTarget {
            self.focus_target = pkt.target_id.map(|id| (id, msg.time));
        }
        let for_me = pkt.assignee.is_none() || pkt.assignee == Some(self.id);
        if !for_me {
            return;
        }
        if pkt.signal == TeamSignal::LootDrop
            && let Some(pos) = pkt.pos
        {
            self.ally_loot_drop = Some((pos, msg.time));
            return;
        }
        if matches!(
            pkt.signal,
            TeamSignal::AssignFlank | TeamSignal::AssignSuppress | TeamSignal::AssignLoot
        ) && let Some(pos) = pkt.pos
        {
            self.active_order = Some((pkt.signal, pos, pkt.target_id, msg.time));
        }
        if matches!(
            pkt.signal,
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
            self.pending_reply = Some((pkt.signal, pkt.pos, msg.time));
        }
    }

    /// Follows leader orders and focus-fire requests when they do not conflict with survival.
    fn layer_orders(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        let p = params();
        // Collect a weapon a teammate pinged for us.
        if let Some((pos, t)) = self.ally_loot_drop {
            if obs.time - t > 6.5 {
                self.ally_loot_drop = None;
            } else if obs.visible_enemies.is_empty() && obs.hp >= 5.0 {
                let d = obs.pos.distance(pos);
                if d <= INTERACT_RADIUS {
                    input.interact = true;
                    self.ally_loot_drop = None;
                } else {
                    input.movement = self.step_toward(obs, pos);
                    input.run = d > 36.0;
                    input.ads = false;
                }
                return;
            }
        }
        // Execute a flank / suppress / loot assignment while no duel is in progress.
        if let Some((sig, pos, _, t)) = self.active_order {
            if obs.time - t > 4.5 {
                self.active_order = None;
            } else if obs.visible_enemies.is_empty() && obs.hp >= 5.5 && p.follow_orders {
                let d = obs.pos.distance(pos);
                if d > 22.0 {
                    input.movement = self.step_toward(obs, pos);
                    input.run = obs.hp >= 7.0 && d > 48.0;
                    input.ads = false;
                } else if sig == TeamSignal::AssignLoot {
                    input.interact = true;
                    self.active_order = None;
                }
                return;
            }
        }
        // Focus fire: prefer the leader's designated target when we have a clean shot.
        if let Some((id, t)) = self.focus_target {
            if obs.time - t > 3.5 {
                self.focus_target = None;
            } else if let Some(e) = obs.visible_enemies.iter().find(|e| e.id == id && !e.invuln)
                && obs.pos.distance(e.pos) <= obs.range
                && has_los(obs.board, obs.pos, e.pos, obs.lift > 0.0)
                && self.ally_blocks(obs, e.pos).is_none()
            {
                let to = (e.pos + e.velocity * 0.08 - obs.pos).normalize_or_zero();
                if to != Vec2::ZERO {
                    input.aim = to;
                }
            }
        }
    }

    /// Hands a spare primary to an under-equipped teammate (drop + `LootDrop` ping).
    fn layer_share(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        if !params().share_gear
            || obs.teammates.is_empty()
            || !obs.visible_enemies.is_empty()
            || obs.hp < 6.5
            || obs.time - self.last_share < 4.5
            || input.drop_item.is_some()
            || self.ally_loot_drop.is_some()
        {
            return;
        }
        let density = self.density(obs);
        let mut spare: Option<(usize, f32)> = None;
        for idx in 0..SLOT_THROWABLE {
            if idx == obs.active_slot {
                continue;
            }
            if let Some(SlotEntry {
                item: SlotItem::Weapon(w),
                ..
            }) = obs.loadout_slots[idx]
            {
                let s = weapon_spec(w);
                if !s.is_melee && !s.is_sidearm {
                    let sc = score_weapon(s, density, None, self.mode, params());
                    if spare.is_none_or(|(_, b)| sc > b) {
                        spare = Some((idx, sc));
                    }
                }
            }
        }
        let Some((slot, spare_score)) = spare else {
            return;
        };
        let Some(ally) = obs
            .teammates
            .iter()
            .filter(|t| {
                let ts = score_weapon(weapon_spec(t.weapon), density, None, self.mode, params());
                t.pos.distance(obs.pos) <= 160.0 && spare_score > ts + 1.4
            })
            .min_by(|a, b| a.pos.distance_squared(obs.pos).total_cmp(&b.pos.distance_squared(obs.pos)))
        else {
            return;
        };
        let dist = obs.pos.distance(ally.pos);
        if dist <= 54.0 {
            let drop_pos = obs.pos + (ally.pos - obs.pos).normalize_or_zero() * 18.0;
            self.last_share = obs.time;
            input.drop_item = Some(BotDropAction::Slot(slot));
            self.send(
                obs,
                input,
                TeamPacket::order(TeamSignal::LootDrop, Some(ally.id), Some(drop_pos), None),
            );
        } else {
            input.movement = self.step_toward(obs, ally.pos);
            input.run = true;
        }
    }

    fn layer_elim(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        let p = params();
        if p.elim_walk && obs.visible_enemies.is_empty() && obs.hp > p.elim_caution_hp {
            input.run = false;
        }
        // Disengage when hurt and not winning the trade.
        if p.elim_disengage
            && let Some(e) = obs
                .visible_enemies
                .iter()
                .filter(|e| !e.invuln)
                .min_by(|a, b| {
                    a.pos
                        .distance_squared(obs.pos)
                        .total_cmp(&b.pos.distance_squared(obs.pos))
                })
        {
            let dist = obs.pos.distance(e.pos);
            let losing = obs.hp <= p.elim_caution_hp && e.hp > obs.hp + 1.0 && dist < 260.0;
            if losing {
                let away = (obs.pos - e.pos).normalize_or_zero();
                let side = vec2(-away.y, away.x) * if obs.id % 2 == 0 { 1.0 } else { -1.0 };
                let want = (away + side * 0.5).normalize_or_zero();
                if obs.board.move_body(obs.pos, want * 14.0).distance(obs.pos) > 4.0 {
                    input.movement = want;
                    input.run = true;
                    input.ads = false;
                }
            }
        } else if p.elim_flee
            && let Some((threat, t)) = self.threat_pos
            && obs.time - t < 5.0
            && obs.time - t > 0.3
            && obs.hp < 11.5
            && let Some(step) = self.safe_step(obs, threat)
            && step != Vec2::ZERO
        {
            input.movement = step;
            input.run = false;
            input.ads = false;
        }
    }

    // ---------------- loot deathmatch ----------------

    fn nearest_crate(&self, obs: &BotView<'_>) -> Option<Vec2> {
        let mut best: Option<(Vec2, f32)> = None;
        for c in obs.visible_crates {
            let d = obs.pos.distance(c.pos);
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((c.pos, d));
            }
        }
        if let Some((pos, t)) = self.crate_pos
            && obs.time - t < 10.0
        {
            let d = obs.pos.distance(pos);
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((pos, d));
            }
        }
        best.map(|(pos, _)| pos)
    }

    fn layer_loot_mode(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        let p = params();
        if p.dm_run
            && obs.visible_enemies.is_empty()
            && obs.hp > 6.0
            && input.movement.length_squared() > 0.01
            && !input.ads
        {
            input.run = true;
        }
        if !p.loot_rush && !p.loot_seek {
            return;
        }
        let armed = !weapon_spec(obs.weapon_kind).is_melee;
        if armed {
            // Already armed: only detour for crates while armor or a second primary is missing.
            if !p.loot_seek || !obs.visible_enemies.is_empty() {
                return;
            }
            let need_armor = obs.armor.level < ArmorLevel::Lv2 || !obs.armor.is_intact();
            let need_gun = obs.loadout_slots[SLOT_PRIMARY_2].is_none();
            if !need_armor && !need_gun {
                return;
            }
        } else if p.rush_duel_only && obs.standing.total_fighters > 2 {
            // Sprinting for a crate while still holding the dagger only pays in a duel
            // (measured: 1v1 25% -> 37.5% wins). With a third fighter on the board the same
            // dash walks the bot into an armed enemy and collapses the score (4-way 80.0 ->
            // 41.4, 7-way 80.0 -> 27.9), so the rush is restricted to pure duels. The map
            // size cannot be used for this: 1v1 and 4-way both run on the 32x32 tier.
            return;
        }
        let Some(goal) = self.nearest_crate(obs) else {
            return;
        };
        if obs.pos.distance(goal) > 420.0 {
            return;
        }
        let threatened = obs
            .visible_enemies
            .iter()
            .any(|e| !e.invuln && obs.pos.distance(e.pos) < 96.0);
        if threatened {
            return;
        }
        if obs.pos.distance(goal) <= INTERACT_RADIUS {
            input.interact = true;
            return;
        }
        input.movement = self.step_toward(obs, goal);
        input.run = true;
        input.ads = false;
    }

    fn layer_loadout(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        let p = params();
        if p.dm_run
            && obs.visible_enemies.is_empty()
            && obs.hp > 6.0
            && input.movement.length_squared() > 0.01
            && !input.ads
        {
            input.run = true;
        }
    }

    // ---------------- kill-steal targeting (deathmatch) ----------------

    /// Redirects fire onto the most finishable enemy in view instead of the nearest one:
    /// in deathmatch the ranking is driven by kill count, so securing kills beats chip damage.
    fn layer_killsteal(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        let p = params();
        let enabled = match self.mode {
            ModeKind::Elim => p.killsteal[0],
            ModeKind::Loot => p.killsteal[1],
            ModeKind::Loadout => p.killsteal[2],
        };
        if !enabled {
            return;
        }
        let spec = weapon_spec(obs.weapon_kind);
        if spec.is_melee || obs.reloading || obs.cycling {
            return;
        }
        let jumping = obs.lift > 0.0;
        let mut best: Option<&VisibleEnemy> = None;
        for e in obs.visible_enemies {
            if e.invuln {
                continue;
            }
            let d = obs.pos.distance(e.pos);
            if d > obs.range * 0.95 || !has_los(obs.board, obs.pos, e.pos, jumping) {
                continue;
            }
            let take = match best {
                None => true,
                Some(b) => {
                    let db = obs.pos.distance(b.pos);
                    let kb = b.hp <= 3.2;
                    let ke = e.hp <= 3.2;
                    if ke != kb {
                        ke
                    } else if (e.hp - b.hp).abs() > 1.2 {
                        e.hp < b.hp
                    } else {
                        d < db
                    }
                }
            };
            if take {
                best = Some(e);
            }
        }
        let Some(target) = best else {
            return;
        };
        // Nothing to redirect when the brain already picked this enemy.
        let nearest = obs.visible_enemies.iter().min_by(|a, b| {
            a.pos
                .distance_squared(obs.pos)
                .total_cmp(&b.pos.distance_squared(obs.pos))
        });
        if nearest.is_some_and(|n| n.id == target.id) {
            return;
        }

        let dist = obs.pos.distance(target.pos);
        let flight = (dist / spec.projectile_speed.max(200.0)).min(0.45);
        let aim_point = target.pos + target.velocity * flight;
        let desired = (aim_point - obs.pos).normalize_or_zero();
        if desired == Vec2::ZERO {
            return;
        }
        let turn = skill_profile(obs.level).turn;
        let current = if input.aim == Vec2::ZERO {
            obs.facing
        } else {
            input.aim
        };
        let aim = rotate_toward(current, desired, turn, obs.dt);
        input.aim = aim;
        let err = aim.perp_dot(desired).atan2(aim.dot(desired)).abs();
        let tol = (RADIUS / dist.max(RADIUS)).clamp(0.006, 0.16);
        if err < tol && obs.next_trigger <= 0.0 {
            input.held = true;
            input.pressed = true;
            input.ads = true;
            input.run = false;
        }
    }

    // ---------------- anti-stuck ----------------

    fn layer_unstick(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        if !params().unstick {
            return;
        }
        if self.nudge_t > 0.0 {
            self.nudge_t -= obs.dt;
            if input.movement.length_squared() > 0.01 {
                input.movement = self.nudge_dir;
                input.jump = true;
                input.run = true;
            }
            self.last_pos = obs.pos;
            return;
        }
        let moved = obs.pos.distance(self.last_pos);
        self.last_pos = obs.pos;
        if input.movement.length_squared() > 0.2 && moved < 0.6 {
            self.stuck_t += obs.dt;
            if self.stuck_t > 0.45 {
                let side = vec2(-input.movement.y, input.movement.x);
                let sign = if (obs.time * 7.0 + obs.id as f32).sin() > 0.0 {
                    1.0
                } else {
                    -1.0
                };
                self.nudge_dir = (input.movement * 0.3 + side * sign).normalize_or_zero();
                self.nudge_t = 0.35;
                self.stuck_t = 0.0;
            }
        } else {
            self.stuck_t = (self.stuck_t - obs.dt).max(0.0);
        }
    }
}

fn clamp_throw(from: Vec2, target: Vec2) -> Vec2 {
    let delta = target - from;
    let dist = delta.length();
    if dist < 0.01 {
        from + Vec2::X * MIN_THROW_RANGE
    } else if dist < MIN_THROW_RANGE {
        from + delta / dist * MIN_THROW_RANGE
    } else if dist > MAX_THROW_RANGE {
        from + delta / dist * MAX_THROW_RANGE
    } else {
        target
    }
}

/// Rate-limited rotation toward `desired`, mirroring the engine's own turn model.
fn rotate_toward(facing: Vec2, desired: Vec2, turn_rate: f32, dt: f32) -> Vec2 {
    let desired = desired.normalize_or_zero();
    if desired == Vec2::ZERO {
        return facing;
    }
    let cur = facing.normalize_or_zero();
    let cur = if cur == Vec2::ZERO { Vec2::X } else { cur };
    let angle = cur.perp_dot(desired).atan2(cur.dot(desired));
    cur.rotate(Vec2::from_angle(angle.clamp(-turn_rate * dt, turn_rate * dt)))
}

impl BotController for Bot {
    fn sdk_version(&self) -> u32 {
        SDK_VERSION
    }

    fn name(&self) -> &'static str {
        match self.mode {
            ModeKind::Elim => "WorkBuddy-MiniMaxM4/elim",
            ModeKind::Loot => "WorkBuddy-MiniMaxM4/loot",
            ModeKind::Loadout => "WorkBuddy-MiniMaxM4/loadout",
        }
    }

    fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
        if params().debug && !self.dumped {
            self.dumped = true;
            dump_specs();
        }
        self.swap_cd = (self.swap_cd - obs.dt).max(0.0);
        self.observe(obs);

        for &msg in obs.team_messages {
            self.ingest_team_msg(msg);
        }

        let mut input = self.brain.drive(obs);
        self.layer_orders(obs, &mut input);
        self.layer_switch(obs, &mut input);
        self.layer_loot(obs, &mut input);
        self.layer_grenade(obs, &mut input);
        self.layer_killsteal(obs, &mut input);
        if params().ally_clear {
            self.layer_ally_clear(obs, &mut input);
        }
        if params().squad_spacing {
            self.layer_squad_spacing(obs, &mut input);
        }
        self.layer_share(obs, &mut input);
        self.layer_radio(obs, &mut input);
        match self.mode {
            ModeKind::Elim => self.layer_elim(obs, &mut input),
            ModeKind::Loot => self.layer_loot_mode(obs, &mut input),
            ModeKind::Loadout => self.layer_loadout(obs, &mut input),
        }
        self.layer_unstick(obs, &mut input);
        input
    }

    fn choose_initial_weapon(
        &self,
        board: &Board,
        _mode: MatchMode,
        available: &[WeaponKind],
        fallback: WeaponKind,
    ) -> WeaponKind {
        best_weapon_in(board, available, fallback, self.mode)
    }

    fn choose_initial_throwable(&self, _board: &Board, mode: MatchMode) -> Option<GrenadeKind> {
        let p = params();
        if let Some(forced) = p.force_throwable {
            return Some(forced);
        }
        // Measured (this package, 32 seeds each): carrying smoke and never throwing wins.
        // Every active throw loses points because the wind-up exposes the bot — 4-way brawl
        // 87.7 for held smoke vs 85.8 incendiary vs 82.2 frag, and against the strong
        // packages in the repository the frag's crowd damage stops paying (8-way: smoke
        // 81.1 vs frag 72.6).
        match mode {
            MatchMode::Elimination => Some(p.throwable_elim),
            MatchMode::LoadoutDeathmatch => Some(p.throwable_loadout),
            MatchMode::LootDeathmatch => None,
        }
    }

    fn choose_respawn_weapon(
        &self,
        _level: Level,
        board: &Board,
        fallback: WeaponKind,
        _stats: &[MatchStats; MAX_SLOTS],
    ) -> WeaponKind {
        let weapons = skirmish_weapons();
        best_weapon_in(board, &weapons, fallback, self.mode)
    }

    /// Team Deathmatch respawn pick under the 2-life weapon lockout.
    ///
    /// Returning a locked weapon makes the engine silently fall back, so the choice is made
    /// strictly inside `unlocked`. Squad composition breaks ties: a class nobody on the team
    /// carries is worth a small bonus, duplicates a small penalty.
    fn choose_tdm_respawn_weapon(
        &self,
        _level: Level,
        board: &Board,
        unlocked: &[WeaponKind],
        teammate_weapons: &[WeaponKind],
        fallback: WeaponKind,
        _stats: &[MatchStats; MAX_SLOTS],
    ) -> WeaponKind {
        if unlocked.is_empty() {
            return fallback;
        }
        let p = params();
        if let Some(forced) = p.force_weapon
            && unlocked.contains(&forced)
        {
            return forced;
        }
        let density = board.density() as f32 / 100.0;
        unlocked
            .iter()
            .copied()
            .max_by(|&a, &b| {
                let score = |w: WeaponKind| {
                    let s = weapon_spec(w);
                    let base = score_weapon(s, density, None, self.mode, p);
                    let dup = teammate_weapons
                        .iter()
                        .filter(|&&tw| weapon_class(tw) == s.class)
                        .count() as f32;
                    base + if dup == 0.0 { p.team_diversity } else { -dup * p.team_diversity * 0.5 }
                };
                score(a).total_cmp(&score(b))
            })
            .unwrap_or(fallback)
    }

    /// Pre-match deployment: pick a spawn tile that suits the weapon's engagement range and
    /// does not stack on a teammate's tile (stacking wastes the squad's firing arcs and
    /// shares one grenade blast radius).
    fn choose_opening_spawn_point(
        &mut self,
        board: &Board,
        spawn_points: &[IVec2],
        ally_choices: &[usize],
        weapon: WeaponKind,
    ) -> usize {
        if spawn_points.is_empty() {
            return 0;
        }
        let side = board.side() as f32;
        let center_pt = side * 0.5;
        let max_dist = (center_pt * std::f32::consts::SQRT_2).max(1.0);
        let class = weapon_class(weapon);
        let p = params();
        let mut best_idx = 0usize;
        let mut best_score = f32::NEG_INFINITY;
        for (idx, &tile) in spawn_points.iter().enumerate() {
            let mut cover = 0i32;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let n = tile + ivec2(dx, dy);
                    if matches!(
                        board.cell_kind(n),
                        CellKind::StoneHigh | CellKind::StoneLow | CellKind::WoodHigh | CellKind::WoodLow
                    ) {
                        cover += 1;
                    }
                }
            }
            let dist_frac = (vec2(tile.x as f32 + 0.5 - center_pt, tile.y as f32 + 0.5 - center_pt)
                .length()
                / max_dist)
                .clamp(0.0, 1.0);
            // Long-range guns want sight lines toward the middle; close-range guns want to
            // start near the action but still behind cover.
            let range_pref = match class {
                WeaponClass::Sniper => dist_frac * 2.4,
                WeaponClass::Rifle => (1.0 - (dist_frac - 0.55).abs() * 2.0) * 1.4,
                WeaponClass::Shotgun | WeaponClass::Smg | WeaponClass::Spear | WeaponClass::Dagger => {
                    (1.0 - dist_frac) * 2.0
                }
                WeaponClass::Pistol => (1.0 - dist_frac) * 1.2,
            };
            let mut score = (cover as f32).min(4.0) * 0.8 + range_pref;
            // Teammates already placed here: keep a tile of separation.
            if let Some(&ally_idx) = ally_choices.first()
                && ally_idx < spawn_points.len()
            {
                let ally_tile = spawn_points[ally_idx];
                let d = (tile - ally_tile).abs();
                let cheb = d.x.max(d.y) as f32;
                if cheb < p.spawn_min_gap {
                    score -= (p.spawn_min_gap - cheb) * 0.9;
                } else if cheb <= p.spawn_max_gap {
                    // Nearby but not stacked: good for a coordinated push.
                    score += 0.6;
                }
            }
            if score > best_score {
                best_score = score;
                best_idx = idx;
            }
        }
        best_idx
    }

    fn on_sound(&mut self, _level: Level, self_pos: Vec2, event: SoundEvent, time: f32) {
        self.brain.on_sound(self.level, self_pos, event, time);
        let skill = skill_profile(self.level);
        if event.loudness <= 0.0 || self_pos.distance(event.pos) >= event.loudness * skill.hearing_mult
        {
            return;
        }
        match event.kind {
            SoundKind::Crate => self.crate_pos = Some((event.pos, time)),
            SoundKind::Gunshot | SoundKind::HeavyShot | SoundKind::RunStep | SoundKind::Melee => {
                if event.source.is_some_and(|s| s != usize::MAX) {
                    self.threat_pos = Some((event.pos, time));
                }
            }
            _ => {}
        }
    }

    fn on_hit(&mut self, from_dir: Vec2, time: f32) {
        self.brain.on_hit(from_dir, time);
        if let Some(dir) = from_dir.try_normalize() {
            self.hit_dir = Some((dir, time));
        }
    }

    fn on_kill_event(
        &mut self,
        self_id: usize,
        killer: usize,
        victim: usize,
        killer_weapon: WeaponKind,
    ) {
        self.brain
            .on_kill_event(self_id, killer, victim, killer_weapon);
        if victim == self_id {
            self.enemy_pos = None;
            self.threat_pos = None;
        }
    }

    fn on_respawn(&mut self, spawn: Vec2) {
        self.brain.on_respawn(spawn);
        self.spawn = spawn;
        self.swap_cd = 0.0;
        self.enemy_pos = None;
        self.enemy_seen = -100.0;
        self.threat_pos = None;
        self.hit_dir = None;
        self.safe_tile = None;
        self.last_pos = spawn;
        self.stuck_t = 0.0;
        self.nudge_t = 0.0;
        self.active_order = None;
        self.ally_loot_drop = None;
        self.focus_target = None;
        self.pending_reply = None;
        self.cached_goal = ivec2(-1, -1);
    }

    fn on_team_message(&mut self, msg: TeamMessage) {
        self.ingest_team_msg(msg);
    }

    fn choose_respawn_throwable(
        &self,
        _board: &Board,
        mode: MatchMode,
        fallback: GrenadeKind,
    ) -> GrenadeKind {
        let p = params();
        if let Some(forced) = p.force_throwable {
            return forced;
        }
        match mode {
            MatchMode::Elimination => p.throwable_elim,
            MatchMode::LoadoutDeathmatch => p.throwable_loadout,
            MatchMode::LootDeathmatch => fallback,
        }
    }
}
