use crate::balance::config_weapons_dir;
use crate::json_io::JsonValue;
use crate::localization::{Language, settings_dir};
use crate::sim_math::*;
use std::{fs, io, ops::Index, path::PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gun {
    Carbine,
    Shotgun,
    Crossbow,
    Catalog(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FireMode {
    Auto,
    Burst,
    Single,
}

impl FireMode {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Burst, Self::Single];

    pub fn letter(self) -> &'static str {
        match self {
            Self::Auto => "A",
            Self::Burst => "B",
            Self::Single => "S",
        }
    }

    pub fn supported(self, _gun: Gun) -> bool {
        true
    }

    fn enabled_field(self) -> Field {
        match self {
            Self::Auto => Field::AutoEnabled,
            Self::Burst => Field::BurstEnabled,
            Self::Single => Field::SingleEnabled,
        }
    }

    pub fn interval_field(self) -> Field {
        match self {
            Self::Auto => Field::AutoInterval,
            Self::Burst => Field::BurstInterval,
            Self::Single => Field::SingleInterval,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Field {
    Damage,
    Capacity,
    Offset,
    Weight,
    AimTime,
    Range,
    Pellets,
    MuzzleSpread,
    Speed,
    Rate,
    ReloadTime,
    Recoil,
    CameraShake,
    AutoEnabled,
    BurstEnabled,
    SingleEnabled,
    AutoInterval,
    BurstInterval,
    SingleInterval,
    BurstSpacing,
    AimLook,
    IdleMin,
    IdleMax,
    WalkMin,
    WalkMax,
    RunMin,
    RunMax,
    AimIdleMin,
    AimIdleMax,
    AimWalkMin,
    AimWalkMax,
    AirSpread,
    RoundLoadTime,
    Flash,
    Stability,
    Push,
    AdsSpread,
    HipSpread,
    DecayDelay,
    Decay,
    Bloom,
    RecoveryDelay,
    Recovery,
    StowTime,
    DrawTime,
    Zoom,
    AdsTurn,
    ReloadMove,
    AdsMove,
    MoveScale,
}

impl Field {
    pub const ALL: [Self; 50] = [
        Self::Damage,
        Self::Capacity,
        Self::Offset,
        Self::Weight,
        Self::AimTime,
        Self::Range,
        Self::Pellets,
        Self::MuzzleSpread,
        Self::Speed,
        Self::Rate,
        Self::ReloadTime,
        Self::Recoil,
        Self::CameraShake,
        Self::AutoEnabled,
        Self::BurstEnabled,
        Self::SingleEnabled,
        Self::AutoInterval,
        Self::BurstInterval,
        Self::SingleInterval,
        Self::BurstSpacing,
        Self::AimLook,
        Self::IdleMin,
        Self::IdleMax,
        Self::WalkMin,
        Self::WalkMax,
        Self::RunMin,
        Self::RunMax,
        Self::AimIdleMin,
        Self::AimIdleMax,
        Self::AimWalkMin,
        Self::AimWalkMax,
        Self::AirSpread,
        Self::RoundLoadTime,
        Self::Flash,
        Self::Stability,
        Self::Push,
        Self::AdsSpread,
        Self::HipSpread,
        Self::DecayDelay,
        Self::Decay,
        Self::Bloom,
        Self::RecoveryDelay,
        Self::Recovery,
        Self::StowTime,
        Self::DrawTime,
        Self::Zoom,
        Self::AdsTurn,
        Self::ReloadMove,
        Self::AdsMove,
        Self::MoveScale,
    ];

    pub fn label(self, language: Language) -> &'static str {
        let (en, zh) = match self {
            Self::MoveScale => ("MOVE SCALE", "持枪移速×"),
            Self::AdsMove => ("ADS MOVE", "开镜移速×"),
            Self::ReloadMove => ("RELOAD MOVE", "换弹移速×"),
            Self::AdsTurn => ("ADS TURN", "开镜转速×"),
            Self::Zoom => ("ZOOM", "开镜倍率×"),
            Self::DrawTime => ("DRAW TIME S", "切入秒"),
            Self::StowTime => ("STOW TIME S", "收起秒"),
            Self::Recovery => ("RECOVERY", "后坐恢复×"),
            Self::RecoveryDelay => ("RECOVERY DELAY S", "后坐延迟秒"),
            Self::Bloom => ("BLOOM/SHOT", "扩散量/发"),
            Self::Decay => ("DECAY/S", "散布恢复/秒"),
            Self::DecayDelay => ("DECAY DELAY S", "恢复延迟秒"),
            Self::HipSpread => ("HIP SPREAD", "腰射偏移×"),
            Self::AdsSpread => ("ADS SPREAD", "开镜偏移×"),
            Self::Push => ("PUSH PX", "击退距离px"),
            Self::Stability => ("STABILITY %", "受击稳定%"),
            Self::Flash => ("FLASH X", "枪口火光×"),
            Self::IdleMin => ("STILL MIN", "静止下限"),
            Self::IdleMax => ("STILL MAX", "静止上限"),
            Self::WalkMin => ("WALK MIN", "步行下限"),
            Self::WalkMax => ("WALK MAX", "步行上限"),
            Self::RunMin => ("RUN MIN", "奔跑下限"),
            Self::RunMax => ("RUN MAX", "奔跑上限"),
            Self::AimIdleMin => ("ADS STILL MIN", "瞄准静止下限"),
            Self::AimIdleMax => ("ADS STILL MAX", "瞄准静止上限"),
            Self::AimWalkMin => ("ADS WALK MIN", "瞄准步行下限"),
            Self::AimWalkMax => ("ADS WALK MAX", "瞄准步行上限"),
            Self::AirSpread => ("AIRBORNE", "跳跃倍率"),
            Self::RoundLoadTime => ("ROUND LOAD S", "单颗装填（秒）"),
            Self::AimLook => ("LOOK PX", "镜头前探px"),
            Self::Damage => ("PELLET DAMAGE", "单颗弹丸伤害"),
            Self::Capacity => ("CAPACITY", "弹匣容量"),
            Self::Offset => ("OFFSET °", "偏移量（度）"),
            Self::Weight => ("WEIGHT", "枪械重量"),
            Self::AimTime => ("AIM TIME S", "瞄准耗时（秒）"),
            Self::Range => ("RANGE PX", "最大射程px"),
            Self::Pellets => ("PELLETS", "每发弹丸数"),
            Self::MuzzleSpread => ("MUZZLE ARC °", "枪口散布（度）"),
            Self::Speed => ("SPEED U/S", "弹速（单位/秒）"),
            Self::Rate => ("SHOTS/S", "射速（发/秒）"),
            Self::ReloadTime => ("RELOAD S", "换弹耗时（秒）"),
            Self::Recoil => ("RECOIL", "后坐力"),
            Self::CameraShake => ("CAM SHAKE °", "镜头旋转（度）"),
            Self::AutoEnabled | Self::BurstEnabled | Self::SingleEnabled => ("ENABLED", "启用"),
            Self::AutoInterval => ("AUTO GAP S", "全自动间隔（秒）"),
            Self::BurstInterval => ("BURST GAP S", "组间间隔（秒）"),
            Self::SingleInterval => ("SINGLE GAP S", "单发间隔（秒）"),
            Self::BurstSpacing => ("ROUND GAP S", "组内间隔（秒）"),
        };
        language.text(en, zh)
    }

    pub const fn limits(self) -> (f32, f32, f32) {
        match self {
            Self::MoveScale => (0.0, 4.0, 0.01),
            Self::AdsMove => (0.0, 4.0, 0.01),
            Self::ReloadMove => (0.0, 4.0, 0.01),
            Self::AdsTurn => (0.0, 4.0, 0.01),
            Self::Zoom => (1.0, 4.0, 0.01),
            Self::DrawTime => (0.0, 5.0, 0.01),
            Self::StowTime => (0.0, 5.0, 0.01),
            Self::Recovery => (0.05, 10.0, 0.01),
            Self::RecoveryDelay => (0.0, 5.0, 0.01),
            Self::Bloom => (0.0, 1.0, 0.01),
            Self::Decay => (0.0, 10.0, 0.01),
            Self::DecayDelay => (0.0, 5.0, 0.01),
            Self::HipSpread => (0.0, 5.0, 0.01),
            Self::AdsSpread => (0.0, 5.0, 0.01),
            Self::Push => (0.0, 100.0, 1.0),
            Self::Stability => (0.0, 100.0, 1.0),
            Self::Flash => (0.0, 4.0, 0.01),
            Self::IdleMin
            | Self::IdleMax
            | Self::WalkMin
            | Self::WalkMax
            | Self::RunMin
            | Self::RunMax
            | Self::AimIdleMin
            | Self::AimIdleMax
            | Self::AimWalkMin
            | Self::AimWalkMax
            | Self::AirSpread => (0., 64., 0.05),
            Self::RoundLoadTime => (0.05, 10., 0.05),
            Self::AimLook => (0., 220., 5.),
            Self::Damage => (0.01, 250.0, 0.05),
            Self::Capacity => (1.0, 200.0, 1.0),
            Self::Offset => (0.0, 45.0, 0.25),
            Self::Weight => (0.0, 10.0, 0.1),
            Self::AimTime => (0.03, 4.0, 0.05),
            Self::Range => (8.0, 1500.0, 10.0),
            Self::Pellets => (1.0, 32.0, 1.0),
            Self::MuzzleSpread => (0.0, 90.0, 0.1),
            Self::Speed => (20.0, 30000.0, 100.0),
            Self::Rate => (0.1, 1. / 0.03, 0.1),
            Self::ReloadTime => (0.05, 10.0, 0.05),
            Self::Recoil => (0.0, 20.0, 0.25),
            Self::CameraShake => (0.0, 5.0, 0.05),
            Self::AutoEnabled | Self::BurstEnabled | Self::SingleEnabled => (0.0, 1.0, 1.0),
            Self::AutoInterval
            | Self::BurstInterval
            | Self::SingleInterval
            | Self::BurstSpacing => (0.03, 10.0, 0.01),
        }
    }

    fn integer(self) -> bool {
        matches!(
            self,
            Self::Capacity
                | Self::Pellets
                | Self::AutoEnabled
                | Self::BurstEnabled
                | Self::SingleEnabled
        )
    }

    pub const fn json_key(self) -> &'static str {
        match self {
            Self::MoveScale => "move_scale",
            Self::AdsMove => "ads_move",
            Self::ReloadMove => "reload_move",
            Self::AdsTurn => "ads_turn",
            Self::Zoom => "zoom",
            Self::DrawTime => "draw_time",
            Self::StowTime => "stow_time",
            Self::Recovery => "recovery",
            Self::RecoveryDelay => "recovery_delay",
            Self::Bloom => "bloom",
            Self::Decay => "decay",
            Self::DecayDelay => "decay_delay",
            Self::HipSpread => "hip_spread",
            Self::AdsSpread => "ads_spread",
            Self::Push => "push",
            Self::Stability => "stability",
            Self::Flash => "flash",
            Self::Damage => "damage",
            Self::Capacity => "capacity",
            Self::Offset => "offset",
            Self::Weight => "weight",
            Self::AimTime => "aim_time",
            Self::Range => "range",
            Self::Pellets => "pellets",
            Self::MuzzleSpread => "muzzle_spread",
            Self::Speed => "speed",
            Self::Rate => "rate",
            Self::ReloadTime => "reload_time",
            Self::Recoil => "recoil",
            Self::CameraShake => "camera_shake",
            Self::AutoEnabled => "auto_enabled",
            Self::BurstEnabled => "burst_enabled",
            Self::SingleEnabled => "single_enabled",
            Self::AutoInterval => "auto_interval",
            Self::BurstInterval => "burst_interval",
            Self::SingleInterval => "single_interval",
            Self::BurstSpacing => "burst_spacing",
            Self::AimLook => "aim_look",
            Self::IdleMin => "idle_min",
            Self::IdleMax => "idle_max",
            Self::WalkMin => "walk_min",
            Self::WalkMax => "walk_max",
            Self::RunMin => "run_min",
            Self::RunMax => "run_max",
            Self::AimIdleMin => "aim_idle_min",
            Self::AimIdleMax => "aim_idle_max",
            Self::AimWalkMin => "aim_walk_min",
            Self::AimWalkMax => "aim_walk_max",
            Self::AirSpread => "air_spread",
            Self::RoundLoadTime => "round_load_time",
        }
    }
}

#[derive(Clone, Copy)]
pub struct DamageCurve {
    pub points: [Vec2; 6],
}

impl DamageCurve {
    fn preset(gun: Gun) -> Self {
        let family = match gun {
            Gun::Catalog(i) => crate::weapon::FIREARMS[i].group,
            Gun::Carbine => "rifles",
            Gun::Shotgun => "shotguns",
            Gun::Crossbow => "crossbow",
        };
        let points = match family {
            "crossbow" => [
                (0., 1.),
                (0.25, 0.98),
                (0.50, 0.94),
                (0.75, 0.88),
                (0.90, 0.82),
                (1., 0.75),
            ],
            "pistols" => [
                (0., 1.),
                (0.12, 0.91),
                (0.24, 0.43),
                (0.45, 0.19),
                (0.75, 0.09),
                (1., 0.08),
            ],
            "smgs" => [
                (0., 1.),
                (0.2, 0.92),
                (0.39, 0.73),
                (0.54, 0.28),
                (0.68, 0.12),
                (1., 0.05),
            ],
            "shotguns" => [
                (0., 1.),
                (0.22, 0.98),
                (0.32, 0.87),
                (0.38, 0.31),
                (0.7, 0.15),
                (1., 0.12),
            ],
            "snipers" => [
                (0., 1.),
                (0.15, 0.94),
                (0.35, 0.90),
                (0.6, 0.86),
                (0.85, 0.83),
                (1., 0.77),
            ],
            _ => [
                (0., 1.),
                (0.12, 1.),
                (0.32, 0.79),
                (0.57, 0.43),
                (0.78, 0.22),
                (1., 0.14),
            ],
        };
        Self {
            points: points.map(|(x, y)| vec2(x, y)),
        }
    }

    // Monotone cubic Hermite interpolation. Adjacent segments share their tangent.
    pub fn sample(&self, x: f32) -> f32 {
        let points = &self.points;
        let i = points[1..]
            .iter()
            .position(|p| x <= p.x)
            .unwrap_or(points.len() - 2);
        let slope = |j: usize| (points[j + 1].y - points[j].y) / (points[j + 1].x - points[j].x);
        let tangent = |j: usize| {
            if j == 0 {
                return slope(0);
            }
            if j + 1 == points.len() {
                return slope(j - 1);
            }
            let (a, b) = (slope(j - 1), slope(j));
            if a * b <= 0. {
                0.
            } else {
                2. * a * b / (a + b)
            }
        };
        let (a, b) = (points[i], points[i + 1]);
        let h = b.x - a.x;
        let t = ((x - a.x) / h).clamp(0., 1.);
        let u = 1. - t;
        u * u * ((1. + 2. * t) * a.y + t * h * tangent(i))
            + t * t * ((3. - 2. * t) * b.y - u * h * tangent(i + 1))
    }

    pub fn move_point(&mut self, index: usize, point: Vec2) {
        let x = if index == 0 {
            0.
        } else if index + 1 == self.points.len() {
            1.
        } else {
            point
                .x
                .max(self.points[index - 1].x + 0.015)
                .min(self.points[index + 1].x - 0.015)
        };
        self.points[index] = vec2(x, point.y.clamp(0., 1.));
    }

    fn load(&mut self, line: &str) {
        let Some((_, data)) = line.split_once('|') else {
            return;
        };
        let mut points = self.points;
        let mut values = data.split_whitespace().map(|s| s.parse::<f32>().ok());
        for p in &mut points {
            let (Some(Some(x)), Some(Some(y))) = (values.next(), values.next()) else {
                return;
            };
            if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
                return;
            }
            *p = vec2(x, y);
        }
        if points[0].x == 0.
            && points[5].x == 1.
            && points.windows(2).all(|w| w[1].x - w[0].x >= 0.0149)
        {
            self.points = points;
        }
    }

    fn apply_json(&mut self, arr: &[JsonValue]) {
        let mut points = self.points;
        for (dst, item) in points.iter_mut().zip(arr.iter()) {
            let Some(pair) = item.as_array() else {
                return;
            };
            let (Some(x), Some(y)) = (
                pair.first().and_then(JsonValue::as_f32),
                pair.get(1).and_then(JsonValue::as_f32),
            ) else {
                return;
            };
            if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
                return;
            }
            *dst = vec2(x, y);
        }
        if arr.len() >= 6
            && points[0].x == 0.
            && points[5].x == 1.
            && points.windows(2).all(|w| w[1].x - w[0].x >= 0.0149)
        {
            self.points = points;
        }
    }

    fn to_json(&self) -> JsonValue {
        JsonValue::Array(
            self.points
                .iter()
                .map(|p| {
                    JsonValue::Array(vec![
                        JsonValue::Number(f64::from(p.x)),
                        JsonValue::Number(f64::from(p.y)),
                    ])
                })
                .collect(),
        )
    }
}
#[derive(Clone, Copy)]
pub struct GunSettings {
    values: [f32; Field::ALL.len()],
    pub curve: DamageCurve,
}

impl Index<Field> for GunSettings {
    type Output = f32;

    fn index(&self, field: Field) -> &Self::Output {
        &self.values[field as usize]
    }
}

impl GunSettings {
    pub fn factory(gun: Gun) -> Self {
        let mut out = Self::defaults(gun);
        if let Some(raw) = crate::balance::embedded_weapon_json(&gun_json_filename(gun))
            && let Some(root) = JsonValue::parse(raw)
        {
            out.apply_json(&root);
        }
        out
    }

    pub fn defaults(gun: Gun) -> Self {
        let base = match gun {
            Gun::Catalog(i) if crate::weapon::FIREARMS[i].group == "smgs" => [
                11., 28., 3.6, 0.82, 0.095, 325., 1., 0., 5700., 12.5, 1.12, 1.35, 0.075, 1., 1.,
                1., 0.08, 0.22, 0.14, 0.068, 0.,
            ],
            Gun::Catalog(i) => {
                let sniper = matches!(crate::weapon::FIREARMS[i].group.as_bytes(), b"snipers");
                if sniper {
                    [
                        95., 5., 0.65, 2., 0.48, 950., 1., 0., 9000., 1., 1.8, 4., 0.2, 0., 0., 1.,
                        0.85, 0.85, 1.80, 0.1, 145.,
                    ]
                } else {
                    [
                        10., 15., 4., 0.55, 0.08, 290., 1., 0., 5200., 6., 0.95, 1.5, 0.08, 1.,
                        1., 1., 0.16, 0.32, 0.18, 0.075, 0.,
                    ]
                }
            }
            Gun::Carbine => [
                10., 30.0, 3.0, 1.0, 0.10, 390.0, 1.0, 0.0, 6000.0, 7.142857, 1.20, 2.5, 0.12, 1.0,
                1.0, 1.0, 0.10, 0.24, 0.14, 0.08, 0.,
            ],
            Gun::Shotgun => [
                8.5, 6.0, 4.0, 1.2, 0.18, 180.0, 7.0, 18.0, 4200.0, 1.5384616, 0.48, 3.0, 0.18,
                1.0, 0.0, 1.0, 0.65, 0.65, 0.45, 0.08, 0.,
            ],
            Gun::Crossbow => [
                75., 1.0, 0.8, 0.9, 0.16, 250.0, 1.0, 0.0, 340.0, 1.0, 1.05, 1.8, 0.08, 0.0, 0.0,
                1.0, 0.25, 0.30, 1.90, 0.08, 45.0,
            ],
        };
        let mut values = [0.; Field::ALL.len()];
        values[..base.len()].copy_from_slice(&base);
        values[Field::MuzzleSpread as usize] = match gun {
            Gun::Catalog(i) => match crate::weapon::FIREARMS[i].group {
                "snipers" => 0.1,
                "pistols" => 0.8,
                "smgs" => 1.2,
                _ => 0.5,
            },
            Gun::Carbine => 0.5,
            Gun::Shotgun => base[Field::MuzzleSpread as usize],
            Gun::Crossbow => 0.15,
        };
        let hip = if matches!(gun,Gun::Catalog(i) if crate::weapon::FIREARMS[i].group=="snipers") {
            14.
        } else {
            1.
        };
        values[base.len()..33].copy_from_slice(&[
            hip,
            1.3 * hip,
            1.25 * hip,
            1.6 * hip,
            1.5 * hip,
            2. * hip,
            0.2,
            0.5,
            0.7,
            1.2,
            2.4 * hip,
            0.55,
        ]);
        values[Field::MoveScale as usize] = 1.0;
        values[Field::AdsMove as usize] = 1.0;
        values[Field::ReloadMove as usize] = 1.0;
        values[Field::AdsTurn as usize] = 1.0;
        values[Field::Zoom as usize] = 1.0;
        values[Field::DrawTime as usize] = 0.32;
        values[Field::StowTime as usize] = 0.0;
        values[Field::Recovery as usize] = 1.0;
        values[Field::RecoveryDelay as usize] = 0.0;
        values[Field::Bloom as usize] = 1. / 6.;
        values[Field::Decay as usize] = 1.2;
        values[Field::DecayDelay as usize] = 0.22;
        values[Field::HipSpread as usize] = 1.0;
        values[Field::AdsSpread as usize] = 1.0;
        values[Field::Push as usize] = 0.0;
        values[Field::Stability as usize] = 100.0;
        values[Field::Flash as usize] = if gun == Gun::Crossbow { 0. } else { 1. };
        if let Gun::Catalog(i) = gun {
            values[Field::DrawTime as usize] = match crate::weapon::FIREARMS[i].group {
                "pistols" => 0.24,
                "smgs" => 0.26,
                _ => 0.32,
            };
        }
        Self {
            values,
            curve: DamageCurve::preset(gun),
        }
    }

    pub fn set(&mut self, field: Field, value: f32) {
        if value.is_finite() {
            let (min, max, _) = field.limits();
            let value = value.clamp(min, max);
            self.values[field as usize] = if field.integer() {
                value.round()
            } else {
                value
            };
            for (low, high) in [
                (Field::IdleMin, Field::IdleMax),
                (Field::WalkMin, Field::WalkMax),
                (Field::RunMin, Field::RunMax),
                (Field::AimIdleMin, Field::AimIdleMax),
                (Field::AimWalkMin, Field::AimWalkMax),
            ] {
                if field == low {
                    self.values[high as usize] = self[high].max(value);
                }
                if field == high {
                    self.values[low as usize] = self[low].min(value);
                }
            }
        }
    }

    pub fn muzzle_direction(&self, baseline: Vec2) -> Vec2 {
        self.muzzle_direction_scaled(baseline, 1.0)
    }

    pub fn muzzle_direction_scaled(&self, baseline: Vec2, spread_mult: f32) -> Vec2 {
        random_direction(
            baseline,
            self[Field::MuzzleSpread].to_radians() * 0.5 * spread_mult,
        )
    }

    fn load_line(&mut self, line: &str, gun: Gun) {
        let versioned = line.strip_prefix("v2 ");
        let line = versioned.unwrap_or(line);
        self.curve.load(line);
        let values = line.split('|').next().unwrap_or("").split_whitespace();
        let legacy_rate = (Field::Rate as usize + 1..=Field::CameraShake as usize + 1)
            .contains(&values.clone().count());
        for (field, token) in Field::ALL.into_iter().zip(values) {
            // Older magazine-fed guns stored an unused zero in the shotgun spread slot.
            if field == Field::MuzzleSpread && versioned.is_none() && gun != Gun::Shotgun {
                continue;
            }
            if let Ok(value) = token.parse() {
                self.set(field, value);
            }
        }
        if legacy_rate {
            let interval = self[Field::Rate].recip();
            self.set(Field::AutoInterval, interval);
            self.set(Field::SingleInterval, interval);
        }
    }

    pub fn rate(self, mode: FireMode) -> f32 {
        if mode == FireMode::Burst {
            3. / (2. * self[Field::BurstSpacing] + self[Field::BurstInterval])
        } else {
            self[mode.interval_field()].recip()
        }
    }
    pub fn set_rate(&mut self, mode: FireMode, rate: f32) {
        if !rate.is_finite() {
            return;
        }
        if mode == FireMode::Burst {
            // Avoid rounding the cycle to f32 before subtracting both inner gaps.
            // At 10 r/s with 50 ms spacing that costs an extra 60 Hz tick.
            let cycle = 3. / f64::from(rate.clamp(0.1, 1. / 0.03));
            let total = cycle as f32;
            let spacing = self[Field::BurstSpacing].clamp(
                ((total - 10.) / 2.).max(0.03),
                ((total - 0.03) / 2.).max(0.03),
            );
            self.set(Field::BurstSpacing, spacing);
            self.set(Field::BurstInterval, (cycle - 2. * f64::from(spacing)) as f32);
        } else {
            self.set(mode.interval_field(), rate.max(0.1).recip());
        }
    }
    pub(crate) fn fitted(mut self, fx: crate::attachments::AttachmentEffects) -> Self {
        use Field::*;
        self.values[AimTime as usize] *= fx.aim_time;
        self.values[ReloadTime as usize] *= fx.reload_time;
        self.values[RoundLoadTime as usize] *= fx.round_load;
        self.values[DrawTime as usize] *= fx.draw_stow;
        self.values[StowTime as usize] *= fx.draw_stow;
        self.values[MoveScale as usize] *= fx.move_scale;
        self.values[AdsMove as usize] *= fx.ads_move;
        self.values[ReloadMove as usize] *= fx.reload_move;
        self.values[AdsTurn as usize] *= fx.ads_turn;
        self.values[Recoil as usize] *= fx.recoil;
        self.values[CameraShake as usize] *= fx.camera_shake;
        self.values[Recovery as usize] *= fx.recovery;
        self.values[Stability as usize] *= fx.stability;
        self.values[MuzzleSpread as usize] *= fx.muzzle_spread;
        self.values[HipSpread as usize] *= fx.hip_spread;
        self.values[AdsSpread as usize] *= fx.ads_spread;
        self.values[WalkMin as usize] *= fx.move_spread;
        self.values[WalkMax as usize] *= fx.move_spread;
        self.values[RunMin as usize] *= fx.move_spread;
        self.values[RunMax as usize] *= fx.move_spread;
        self.values[AimWalkMin as usize] *= fx.move_spread;
        self.values[AimWalkMax as usize] *= fx.move_spread;
        self.values[AirSpread as usize] *= fx.move_spread;
        self.values[Bloom as usize] *= fx.bloom;
        self.values[Decay as usize] *= fx.decay;
        self.values[Range as usize] *= fx.range;
        self.values[Speed as usize] *= fx.speed;
        self.values[Capacity as usize] = fx.capacity(self.capacity()) as f32;
        self.values[AimLook as usize] += fx.aim_look_px;
        self.values[Zoom as usize] = (self[Zoom] + fx.zoom_delta).clamp(0.65, 2.5);
        self
    }

    pub fn capacity(self) -> u8 {
        self[Field::Capacity] as u8
    }

    pub fn mode_enabled(self, mode: FireMode) -> bool {
        self[mode.enabled_field()] != 0.0
    }

    pub fn set_mode_enabled(&mut self, mode: FireMode, enabled: bool) {
        self.set(mode.enabled_field(), if enabled { 1.0 } else { 0.0 });
    }

    pub fn move_scale(self) -> f32 {
        self[Field::MoveScale] * (1.0 + (self[Field::Weight] - 1.0) * 0.12).recip()
    }

    pub fn apply_json(&mut self, root: &JsonValue) {
        // Only old files without explicit intervals use shots per second.
        if let Some(rate) = root.f32_field("rate").filter(|v| *v > 0.)
        {
            for field in [Field::AutoInterval, Field::SingleInterval] {
                if root.get(field.json_key()).is_none() {
                    self.set(field, rate.recip());
                }
            }
        }
        if let Some(arr) = root.get("damage_curve").and_then(JsonValue::as_array) {
            self.curve.apply_json(arr);
        }
        for field in Field::ALL {
            let key = field.json_key();
            if matches!(
                field,
                Field::AutoEnabled | Field::BurstEnabled | Field::SingleEnabled
            ) {
                if let Some(b) = root.bool_field(key) {
                    self.set(field, if b { 1.0 } else { 0.0 });
                    continue;
                }
            }
            if let Some(val) = root.f32_field(key) {
                self.set(field, val);
            }
        }
    }

    pub fn legacy_json(self) -> JsonValue {
        let mut value = self.to_json();
        if let JsonValue::Object(entries) = &mut value {
            entries.retain(|(key, _)| !Field::ALL[33..].iter().any(|f| f.json_key() == key));
            entries[Field::Rate as usize].1 = JsonValue::Number(self[Field::Rate] as f64);
        }
        value
    }
    pub fn to_json(self) -> JsonValue {
        let mut entries = Vec::with_capacity(Field::ALL.len() + 1);
        for field in Field::ALL {
            let val = if matches!(
                field,
                Field::AutoEnabled | Field::BurstEnabled | Field::SingleEnabled
            ) {
                JsonValue::Bool(self[field] != 0.0)
            } else {
                JsonValue::Number(f64::from(if field == Field::Rate {
                    [FireMode::Auto, FireMode::Single, FireMode::Burst]
                        .into_iter()
                        .find(|&m| self.mode_enabled(m))
                        .map_or(self[field], |m| self.rate(m))
                } else {
                    self[field]
                }))
            };
            entries.push((field.json_key().to_owned(), val));
        }
        entries.push(("damage_curve".to_owned(), self.curve.to_json()));
        JsonValue::Object(entries)
    }
}

pub(crate) fn gun_json_filename(gun: Gun) -> String {
    match gun {
        Gun::Carbine => "carbine.json".to_owned(),
        Gun::Shotgun => "shotgun.json".to_owned(),
        Gun::Crossbow => "crossbow.json".to_owned(),
        Gun::Catalog(i) => {
            let asset = &crate::weapon::FIREARMS[i];
            format!("{}-{}.json", asset.group, asset.id)
        }
    }
}

#[derive(Clone, Copy)]
pub struct Tuning {
    pub catalog: [GunSettings; crate::weapon::FIREARMS.len()],
    pub carbine: GunSettings,
    pub shotgun: GunSettings,
    pub crossbow: GunSettings,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            catalog: std::array::from_fn(|i| {
                let k = crate::weapon::FIREARMS[i].kind;
                if matches!(
                    k,
                    crate::weapon::WeaponKind::Pistol
                        | crate::weapon::WeaponKind::Rifle
                        | crate::weapon::WeaponKind::Catalog2
                ) {
                    GunSettings::defaults(Gun::Catalog(i))
                } else {
                    GunSettings::factory(Gun::Catalog(i))
                }
            }),
            carbine: GunSettings::defaults(Gun::Carbine),
            shotgun: GunSettings::defaults(Gun::Shotgun),
            crossbow: GunSettings::defaults(Gun::Crossbow),
        }
    }
}

impl Tuning {
    pub fn gun_mut(&mut self, gun: Gun) -> &mut GunSettings {
        match gun {
            Gun::Catalog(i) => &mut self.catalog[i],
            Gun::Carbine => &mut self.carbine,
            Gun::Shotgun => &mut self.shotgun,
            Gun::Crossbow => &mut self.crossbow,
        }
    }

    fn path() -> PathBuf {
        settings_dir().join("firearms-v1.cfg")
    }

    pub fn load() -> Self {
        let mut tuning = Self {
            catalog: std::array::from_fn(|i| GunSettings::factory(Gun::Catalog(i))),
            carbine: GunSettings::factory(Gun::Carbine),
            shotgun: GunSettings::factory(Gun::Shotgun),
            crossbow: GunSettings::factory(Gun::Crossbow),
        };
        if let Ok(values) = fs::read_to_string(Self::path()) {
            for (line, gun) in values.lines().zip([Gun::Carbine, Gun::Shotgun]) {
                tuning.gun_mut(gun).load_line(line, gun);
            }
        }
        if let Ok(line) = fs::read_to_string(settings_dir().join("crossbow.cfg")) {
            tuning.crossbow.load_line(&line, Gun::Crossbow);
        }
        for (i, asset) in crate::weapon::FIREARMS.iter().enumerate() {
            if let Ok(line) =
                fs::read_to_string(settings_dir().join(format!("{}-{}.cfg", asset.group, asset.id)))
            {
                tuning.catalog[i].load_line(&line, Gun::Catalog(i));
            }
        }
        let weapons_dir = config_weapons_dir();
        let all_guns = [Gun::Carbine, Gun::Shotgun, Gun::Crossbow]
            .into_iter()
            .chain((0..crate::weapon::FIREARMS.len()).map(Gun::Catalog));
        for gun in all_guns {
            let fname = gun_json_filename(gun);
            let json_path = weapons_dir.join(&fname);
            if let Ok(raw) = fs::read_to_string(&json_path)
                && let Some(root) = JsonValue::parse(&raw)
            {
                tuning.gun_mut(gun).apply_json(&root);
            }
        }
        tuning
    }

    pub fn save(self) -> io::Result<()> {
        let weapons_dir = config_weapons_dir();
        fs::create_dir_all(&weapons_dir)?;
        let mut previous = Self::load();
        let all_guns = [Gun::Carbine, Gun::Shotgun, Gun::Crossbow]
            .into_iter()
            .chain((0..crate::weapon::FIREARMS.len()).map(Gun::Catalog));
        for gun in all_guns {
            let file = weapons_dir.join(gun_json_filename(gun));
            let settings = match gun {
                Gun::Catalog(i) => self.catalog[i],
                Gun::Carbine => self.carbine,
                Gun::Shotgun => self.shotgun,
                Gun::Crossbow => self.crossbow,
            };
            let next = settings.to_json();
            let mut before = previous.gun_mut(gun).to_json();
            // Editing one mode in a rate-only file must not reset another mode on reload.
            if next.get("rate") != before.get("rate")
                && let JsonValue::Object(fields) = &mut before
            {
                fields.retain(|(k, _)| !matches!(k.as_str(), "single_interval" | "auto_interval"));
            }
            next.save_changes(&file, &before)?;
        }
        Ok(())
    }
}

/// Accumulate elapsed time at higher precision and round only the comparison
/// to the precision of the editable interval. Starting a shot discards any
/// overshoot, including time spent idle or stalled.
#[derive(Clone, Copy, Default)]
pub(crate) struct ShotClock {
    elapsed: f64,
    interval: f32,
}

impl ShotClock {
    pub fn start(&mut self, interval: f32) {
        self.interval = interval;
        self.elapsed = 0.;
    }

    pub fn advance(&mut self, dt: f32) {
        // A fixed simulation step represents exactly 1 / SIM_HZ. Repeated
        // f32 subtraction leaves a positive residue even after six 60 Hz ticks.
        self.elapsed += if dt == crate::net::protocol::SIM_STEP {
            1. / f64::from(crate::net::protocol::SIM_HZ)
        } else {
            f64::from(dt)
        };
    }

    pub fn remaining(self) -> f32 {
        self.interval - self.elapsed as f32
    }

    pub fn ready(self) -> bool {
        self.remaining() <= 0.
    }

    #[cfg(feature = "client")]
    pub fn fixed_interval(interval: f32) -> f32 {
        use crate::net::protocol::SIM_HZ;
        let ticks = (f64::from(interval) * f64::from(SIM_HZ)).floor() as u32;
        let elapsed = ticks as f32 / SIM_HZ;
        if elapsed >= interval {
            elapsed
        } else {
            (ticks + 1) as f32 / SIM_HZ
        }
    }
}

pub struct FireControl {
    mode: Option<FireMode>,
    burst_remaining: u8,
}

impl FireControl {
    pub fn new(preferred: FireMode, settings: GunSettings) -> Self {
        let mut control = Self {
            mode: Some(preferred),
            burst_remaining: 0,
        };
        control.reconcile(settings);
        control
    }

    pub fn mode(&self) -> Option<FireMode> {
        self.mode
    }

    pub fn set_mode(&mut self, mode: FireMode, settings: GunSettings) {
        if settings.mode_enabled(mode) {
            self.mode = Some(mode);
            self.cancel_burst();
        }
    }

    pub fn reconcile(&mut self, settings: GunSettings) {
        if !self.mode.is_some_and(|mode| settings.mode_enabled(mode)) {
            self.mode = FireMode::ALL
                .into_iter()
                .find(|&mode| settings.mode_enabled(mode));
            self.cancel_burst();
        }
    }

    pub fn cycle(&mut self, settings: GunSettings) -> bool {
        let first = self
            .mode
            .and_then(|mode| FireMode::ALL.iter().position(|&item| item == mode))
            .map_or(0, |index| index + 1);
        let next = FireMode::ALL
            .into_iter()
            .cycle()
            .skip(first)
            .take(FireMode::ALL.len())
            .find(|&mode| settings.mode_enabled(mode));
        if next != self.mode {
            self.mode = next;
            self.cancel_burst();
            return true;
        }
        false
    }

    pub fn wants_shot(&self, held: bool, pressed: bool) -> bool {
        match self.mode {
            Some(FireMode::Auto) => held || pressed,
            Some(FireMode::Burst) => pressed || self.burst_remaining != 0,
            Some(FireMode::Single) => pressed,
            None => false,
        }
    }

    pub fn after_shot(&mut self, mode: FireMode, settings: GunSettings, rounds: u8) -> f32 {
        if mode == FireMode::Burst {
            self.burst_remaining = match self.burst_remaining {
                0 => 2,
                left => left - 1,
            }
            .min(rounds);
            if self.burst_remaining != 0 {
                return settings[Field::BurstSpacing];
            }
        }
        settings[mode.interval_field()]
    }

    pub fn cancel_burst(&mut self) {
        self.burst_remaining = 0;
    }
}

#[derive(Default)]
pub struct Aim {
    shoulder: f32,
    airborne: bool,
    requested: bool,
    moving: bool,
    running: bool,
    pressure: f32,
    hold: f32,
    decay: f32,
    flinch: f32,
}

impl Aim {
    /// Immediately snaps ADS/scoping shut (e.g. on taking fire/burn damage)
    /// and briefly suppresses re-raising for 0.22s so the interruption is unmistakable.
    pub fn interrupt(&mut self) {
        self.shoulder = 0.0;
        self.requested = false;
        self.flinch = 0.22;
    }

    pub fn advance(&mut self, dt: f32, request: bool, airborne: bool, aim_time: f32) {
        let decay = (dt - self.hold).max(0.0);
        self.hold = (self.hold - dt).max(0.0);
        self.pressure = (self.pressure - decay * self.decay).max(0.0);
        self.flinch = (self.flinch - dt).max(0.0);
        self.airborne = airborne;
        let effective_request = request && self.flinch <= 0.0;
        self.requested = effective_request;
        if self.flinch > 0.0 {
            self.shoulder = 0.0;
            return;
        }
        if !airborne || !effective_request {
            let step = dt / aim_time;
            self.shoulder =
                (self.shoulder + if effective_request { step } else { -step }).clamp(0.0, 1.0);
        }
    }

    pub fn ready(&self) -> bool {
        self.requested && !self.airborne && self.shoulder >= 1.0 - f32::EPSILON
    }

    pub fn raising(&self) -> bool {
        self.requested && !self.airborne && !self.ready()
    }

    pub fn pose_progress(&self) -> f32 {
        let progress = if self.airborne { 0.0 } else { self.shoulder };
        progress * progress * (3.0 - 2.0 * progress)
    }

    pub fn set_movement(&mut self, moving: bool, running: bool) {
        self.moving = moving;
        self.running = running;
    }

    pub fn half_angle(&self, settings: GunSettings) -> f32 {
        let factor = if self.airborne {
            settings[Field::AirSpread] * crate::balance::combat_balance().air_scale
        } else {
            let spread = |min: Field, max: Field| {
                settings[min] * (1. - self.pressure) + settings[max] * self.pressure
            };
            let hip = match (self.moving, self.running) {
                (_, true) => spread(Field::RunMin, Field::RunMax),
                (true, false) => spread(Field::WalkMin, Field::WalkMax),
                _ => spread(Field::IdleMin, Field::IdleMax),
            };
            let shouldered = if self.moving {
                spread(Field::AimWalkMin, Field::AimWalkMax)
            } else {
                spread(Field::AimIdleMin, Field::AimIdleMax)
            };
            let raised = self.pose_progress();
            hip * settings[Field::HipSpread] * (1. - raised)
                + shouldered * settings[Field::AdsSpread] * raised
        };
        (settings[Field::Offset] * factor).min(180.).to_radians()
    }

    pub fn fired(&mut self, settings: GunSettings) {
        self.decay = settings[Field::Decay];
        self.pressure = (self.pressure + settings[Field::Bloom]).min(1.0);
        self.hold = settings[Field::DecayDelay];
    }
}

// Spread must not consume the process RNG used by particles, other rooms or seats.
thread_local! {
    static SPREAD: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}
pub(crate) struct SpreadScope(Option<u64>);
impl Drop for SpreadScope {
    fn drop(&mut self) { SPREAD.set(self.0); }
}
pub(crate) fn spread_scope(seed: u64, slot: usize, shot: u64, muzzle: bool) -> SpreadScope {
    let key = seed ^ (slot as u64).rotate_left(48) ^ (shot << 1) ^ muzzle as u64;
    SpreadScope(SPREAD.replace(Some(key)))
}
pub fn random_direction(center: Vec2, half_angle: f32) -> Vec2 {
    if half_angle <= f32::EPSILON {
        return center;
    }
    let angle = if let Some(key) = SPREAD.get() {
        let rng = quad_rand::RandGenerator::new();
        rng.srand(key);
        SPREAD.set(Some(key.wrapping_add(0x9e3779b97f4a7c15)));
        rng.gen_range(-half_angle, half_angle)
    } else {
        rand::gen_range(-half_angle, half_angle)
    };
    center.rotate(Vec2::from_angle(angle))
}

#[test]
fn shot_spread_is_independent_of_other_draws() {
    let shot = |interleave| {
        let _spread = spread_scope(0, 0, 1, false);
        let first = random_direction(Vec2::X, 0.1);
        if interleave {
            let _other = spread_scope(5, 1, 7, true);
            for _ in 0..8 {
                random_direction(Vec2::Y, 0.2);
            }
        }
        (first, random_direction(Vec2::X, 0.1))
    };
    let expected = shot(false);
    assert_ne!(expected.0, expected.1);
    assert_eq!(shot(true), expected);
}

#[test]
fn gun_lab_pressure() {
    use Field::*;
    let mut s = GunSettings::factory(Gun::Carbine);
    let mut a = Aim::default();
    a.fired(s);
    assert_eq!(a.pressure, 1. / 6.);
    a.advance(0.27, false, false, 1.);
    assert!((a.pressure - 0.10666667).abs() < 0.0001);
    for (f, v) in [
        (Bloom, 0.5),
        (Decay, 2.),
        (DecayDelay, 0.1),
        (HipSpread, 2.),
        (AdsSpread, 0.5),
        (Offset, 4.),
    ] {
        s.set(f, v);
    }
    a = Aim::default();
    a.fired(s);
    assert_eq!(a.pressure, 0.5);
    a.advance(0.05, false, false, 1.);
    assert_eq!(a.pressure, 0.5);
    a.advance(0.15, false, false, 1.);
    assert!((a.pressure - 0.3).abs() < 0.0001);
    for (i, (lo, hi)) in [
        (IdleMin, IdleMax),
        (WalkMin, WalkMax),
        (RunMin, RunMax),
        (AimIdleMin, AimIdleMax),
        (AimWalkMin, AimWalkMax),
    ]
    .into_iter()
    .enumerate()
    {
        s.set(lo, 2.);
        s.set(hi, 4.);
        a.set_movement(i == 1 || i == 2 || i == 4, i == 2);
        a.advance(0., false, false, 1.);
        a.shoulder = if i >= 3 { 1. } else { 0. };
        let mut reference=s;
        reference.set(HipSpread,1.);
        reference.set(AdsSpread,1.);
        assert!((a.half_angle(reference).to_degrees()-10.4).abs()<0.001);
        let angle = a.half_angle(s).to_degrees();
        assert!((angle - if i >= 3 { 5.2 } else { 20.8 }).abs() < 0.001);
    }
    s.set(AirSpread, 3.);
    a.advance(0., false, true, 1.);
    assert!(
        (a.half_angle(s).to_degrees() - 12. * crate::balance::combat_balance().air_scale).abs()
            < 0.001
    );
    let decay_sample = |delay, speed| {
        let mut t=s;
        t.set(DecayDelay,delay);
        t.set(Decay,speed);
        let mut aim=Aim::default();
        aim.fired(t);
        aim.advance(0.30,false,false,1.);
        aim.pressure
    };
    let samples=[decay_sample(0.22,1.2),decay_sample(0.1,1.2),decay_sample(0.1,2.)];
    for (p,v) in samples.into_iter().zip([0.404,0.26,0.1]) { assert!((p-v).abs()<0.001); }
    println!("pressure 0.166667->0.5; t=.3 {samples:?}; hip=10.4->20.8 ads=10.4->5.2");
    s.apply_json(&JsonValue::parse(r#"{"rate":4,"single_interval":0.4}"#).unwrap());
    assert_eq!(s[AutoInterval], 0.25);
    assert_eq!(s[SingleInterval], 0.4);
    for m in FireMode::ALL {
        s.set_mode_enabled(m, true);
        s.set(BurstSpacing, 0.1);
        s.set_rate(m, 6.);
        assert!((s.rate(m) - 6.).abs() < 0.001);
        let mut c = FireControl::new(m, s);
        let gaps = [4, 3, 2].map(|n| c.after_shot(m, s, n));
        if m == FireMode::Burst {
            assert_eq!(gaps, [0.1, 0.1, 0.3]);
        } else {
            assert_eq!(gaps, [1. / 6.; 3]);
        }
        s.set(m.interval_field(), 0.5);
        assert!((s.rate(m) - if m == FireMode::Burst { 3. / 0.7 } else { 2. }).abs() < 0.001);
    }
}
