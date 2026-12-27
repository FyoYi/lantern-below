use crate::{
    attachments::{AttachmentKind, AttachmentProperties, WeaponAttachments},
    gun_settings::{Field, FireMode, Tuning},
    localization::Language,
    weapon::{FIREARMS, WeaponKind},
    weapon_settings::{MeleeField, Module, WeaponProfiles},
};

// Additive changes in the displayed units. Never mutate the live gun settings.
#[derive(Clone, Copy, Default)]
pub(super) struct Changes {
    pub damage: f32,
    pub rpm: f32,
    pub rounds: i16,
    pub reload: f32,
    pub range: f32,
    pub spread: f32,
    pub aim_time: f32,
    pub aim_look: f32,
    pub use_live_effects: bool,
}

pub(super) type Lookup = fn(AttachmentKind, &AttachmentProperties) -> Changes;

pub(super) fn live_changes(_: AttachmentKind, _: &AttachmentProperties) -> Changes {
    Changes {
        use_live_effects: true,
        ..Default::default()
    }
}

pub(super) struct Row {
    pub title: &'static str,
    pub value: String,
    pub better: Option<bool>,
    pub gauge: Option<(f32, f32, f32)>,
}

impl Row {
    fn plain(title: &'static str, value: String) -> Self {
        Self {
            title,
            value,
            better: None,
            gauge: None,
        }
    }

    fn gauged(title: &'static str, value: String, base: f32, scale: f32) -> Self {
        Self {
            gauge: Some((base, base, scale)),
            ..Self::plain(title, value)
        }
    }

    fn compare(
        title: &'static str,
        base: f32,
        delta: f32,
        unit: &str,
        lower: bool,
        scale: f32,
    ) -> Self {
        let fmt = |v: f32| {
            format!("{v:.3}")
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        };
        let current = base + delta;
        if fmt(current) == fmt(base) {
            return Self {
                gauge: Some((base, base, scale)),
                ..Self::plain(title, format!("{}{unit}", fmt(base)))
            };
        }
        let sign = if delta > 0. { "+" } else { "-" };
        Self {
            title,
            value: format!(
                "{} -> {}{unit} ({sign}{})",
                fmt(base),
                fmt(current),
                fmt(delta.abs())
            ),
            better: Some((delta < 0.) == lower),
            gauge: Some((base, current, scale)),
        }
    }
}

pub(super) fn rows(
    w: WeaponKind,
    kit: WeaponAttachments,
    tuning: &Tuning,
    p: &WeaponProfiles,
    lang: Language,
    lookup: Lookup,
) -> Vec<Row> {
    let text = |en, zh| lang.text(en, zh);
    let gun = match w {
        WeaponKind::Carbine => tuning.carbine,
        WeaponKind::Shotgun => tuning.shotgun,
        WeaponKind::Crossbow => tuning.crossbow,
        _ => match w.asset_index() {
            Some(i) => tuning.catalog[i],
            None => return melee(w, p, lang),
        },
    };
    let mut sum = Changes::default();
    let mut active_kit = WeaponAttachments::new();
    let mut use_live = false;
    for a in kit.slots.into_iter().flatten().filter(|&a| p.allows(w, a)) {
        active_kit.slots[a.slot().index()] = Some(a);
        let m = lookup(a, &a.tuning());
        if m.use_live_effects {
            use_live = true;
        } else {
            sum.damage += m.damage;
            sum.rpm += m.rpm;
            sum.rounds += m.rounds;
            sum.reload += m.reload;
            sum.range += m.range;
            sum.spread += m.spread;
            sum.aim_time += m.aim_time;
            sum.aim_look += m.aim_look;
        }
    }
    if use_live {
        let fx = active_kit.effects();
        sum.rounds += i16::from(fx.capacity(gun.capacity())) - i16::from(gun.capacity());
        sum.reload += gun[Field::ReloadTime]
            * (if w == WeaponKind::Shotgun {
                fx.round_load
            } else {
                fx.reload_time
            } - 1.0);
        sum.spread += gun[Field::MuzzleSpread] * (fx.muzzle_spread - 1.0);
        sum.aim_time += gun[Field::AimTime] * (fx.aim_time - 1.0);
        sum.aim_look += fx.aim_look_px;
        sum.range += gun[Field::Range] * (fx.range - 1.);
    }
    let bow = w == WeaponKind::Crossbow;
    let shotgun = w == WeaponKind::Shotgun;
    let sniper = w
        .asset_index()
        .is_some_and(|i| FIREARMS[i].group == "snipers");
    let count = gun[Field::Pellets] as u8;
    let pellets = if count > 1 || shotgun {
        format!(" x{count}")
    } else {
        String::new()
    };
    let mut out = vec![Row::compare(
        text("DMG", "基础伤害"),
        gun[Field::Damage],
        sum.damage,
        &pellets,
        false,
        100.,
    )];
    // Nominal cyclic rate, excluding reloads. A three-round burst has two intra-burst gaps.
    let mode = [FireMode::Auto, FireMode::Single, FireMode::Burst]
        .into_iter()
        .find(|&m| gun.mode_enabled(m));
    if let Some(m) = mode {
        let (label, interval) = match m {
            FireMode::Auto => (text("AUTO", "自动射速"), gun[Field::AutoInterval]),
            FireMode::Single => (text("SINGLE", "单发射速"), gun[Field::SingleInterval]),
            FireMode::Burst => (
                text("BURST", "连发射速"),
                (2. * gun[Field::BurstSpacing] + gun[Field::BurstInterval]) / 3.,
            ),
        };
        out.push(Row::compare(
            label,
            (60. / interval).round(),
            sum.rpm,
            text(" rpm", "发/分"),
            false,
            1200.,
        ));
    }
    out.push(Row::compare(
        if bow {
            text("BOLTS", "装箭量")
        } else {
            text("CAP", "弹匣容量")
        },
        gun.capacity() as f32,
        sum.rounds as f32,
        text(" rds", "发"),
        false,
        60.,
    ));
    let reload = if shotgun {
        text("SHELL", "每发装填")
    } else if bow {
        text("REDRAW", "重新上弦")
    } else if sniper {
        text("EMPTY", "空仓换弹")
    } else {
        text("RELOAD", "换弹时间")
    };
    out.push(Row::compare(
        reload,
        gun[Field::ReloadTime],
        sum.reload,
        " s",
        true,
        5.,
    ));
    out.push(Row::compare(
        text("RANGE", "射程"),
        gun[Field::Range],
        sum.range,
        " px",
        false,
        1000.,
    ));
    if bow && count == 1 {
        out.push(Row::plain(
            text("SPEED", "箭速"),
            format!("{:.0} px/s", gun[Field::Speed]),
        ));
    } else {
        out.push(Row::compare(
            text("ARC", "枪口散布"),
            gun[Field::MuzzleSpread],
            sum.spread,
            "°",
            true,
            10.,
        ));
    }
    out.push(Row::compare(
        text("ADS", "举镜时间"),
        gun[Field::AimTime],
        sum.aim_time,
        " s",
        true,
        1.2,
    ));
    out.push(Row::compare(
        text("LOOK", "开镜探视野"),
        gun[Field::AimLook],
        sum.aim_look,
        " px",
        false,
        260.,
    ));
    out.push(Row::gauged(
        text("MOVE", "持枪移速"),
        format!("{:.1}%", gun.move_scale() * 100.),
        gun.move_scale() * 100.,
        100.,
    ));
    if sniper {
        out.push(Row::plain(
            text("TOP UP", "单发补弹"),
            format!(
                "{:.2} s",
                gun[Field::RoundLoadTime] * active_kit.effects().round_load
            ),
        ));
    }
    out
}

fn melee(w: WeaponKind, p: &WeaponProfiles, l: Language) -> Vec<Row> {
    use MeleeField::*;
    let m = p.melee(w);
    let mut out = Vec::new();
    if m.enabled(Module::Thrust) {
        let hit = m.thrust();
        out.push(Row::plain(
            if w == WeaponKind::Saber {
                l.text("SLASH", "挥砍伤害")
            } else {
                l.text("THRUST", "突刺伤害")
            },
            hit.damage.to_string(),
        ));
        out.push(Row::plain(
            l.text("REACH", "攻击距离"),
            format!("{:.1} px", hit.reach),
        ));
        if w == WeaponKind::Saber {
            out.push(Row::plain(
                l.text("ARC", "挥砍角度"),
                format!("{:.0}°", crate::balance::combat_balance().slash_arc_deg),
            ));
        }
    }
    if m.enabled(Module::Throw) {
        out.push(Row::plain(
            l.text("THROW DMG", "投掷伤害"),
            format!("{} - {}", m.value(MinDamage), m.value(MaxDamage)),
        ));
        out.push(Row::plain(
            l.text("THROW RANGE", "投掷距离"),
            format!("{} - {} px", m.value(MinRange), m.value(MaxRange)),
        ));
        out.push(Row::plain(
            l.text("CHARGE", "满蓄时间"),
            format!("{:.2} s", m.value(Charge)),
        ));
    }
    if w == WeaponKind::Spear && m.enabled(Module::Brace) {
        out.push(Row::plain(
            l.text("BRACE SPD", "冲刺移速"),
            format!("{}%", m.value(ChargeSpeed)),
        ));
        out.push(Row::plain(
            l.text("TIP REACH", "矛尖距离"),
            format!("{:.1} px", m.value(BraceReach)),
        ));
    }
    out
}
