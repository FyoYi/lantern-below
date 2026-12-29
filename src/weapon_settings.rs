use crate::attachments::AttachmentKind;
use crate::attachments::{ATTACHMENT_SLOTS, AttachmentSlot};
use crate::balance::config_weapons_dir;
use crate::json_io::JsonValue;
use crate::localization::{Language, settings_dir};
use crate::weapon::{DAGGER_REACH, FIREARMS, MeleeHit, WeaponKind};
use std::{fs, io};

pub const MAX_ATTACK_SOUND: f32 = 2400.0;
pub const MAX_RELOAD_SOUND: f32 = 1200.0;

pub const CATEGORIES: &[(&str, &str, &[WeaponKind])] = &[
    ("RIFLES", "突击步枪", crate::weapon::RIFLES),
    ("DMRS", "射手步枪", crate::weapon::DMRS),
    ("SHOTGUNS", "霰弹枪", crate::weapon::SHOTGUNS),
    ("SMGS", "冲锋枪", crate::weapon::SMGS),
    ("PISTOLS", "手枪", crate::weapon::PISTOLS),
    ("SNIPERS", "狙击枪", crate::weapon::SNIPERS),
    (
        "COLD",
        "冷兵器",
        &[WeaponKind::Crossbow, WeaponKind::Dagger, WeaponKind::Saber, WeaponKind::Spear],
    ),
];

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Module {
    Thrust,
    Throw,
    Brace,
}

impl Module {
    pub const ALL: [Self; 3] = [Self::Thrust, Self::Throw, Self::Brace];

    pub fn label(self, language: Language) -> &'static str {
        match self {
            Self::Thrust => language.text("THRUST", "突刺"),
            Self::Throw => language.text("THROW", "蓄力投掷"),
            Self::Brace => language.text("BRACE", "举矛冲刺"),
        }
    }

    pub fn fields(self) -> &'static [MeleeField] {
        use MeleeField::*;
        match self {
            Self::Thrust => &[Damage, Reach, Width, Push, ThrustTime],
            Self::Throw => &[
                Charge, MinDamage, MaxDamage, MinSpeed, MaxSpeed, MinRange, MaxRange, ThrowPush,
            ],
            Self::Brace => &[
                Hold,
                BraceReach,
                BraceWidth,
                MinContact,
                BraceDamage,
                ChargeSpeed,
                Turn,
                BraceBase,
            ],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum MeleeField {
    Damage,
    Reach,
    Width,
    Push,
    ThrustTime,
    Charge,
    MinDamage,
    MaxDamage,
    MinSpeed,
    MaxSpeed,
    MinRange,
    MaxRange,
    ThrowPush,
    Hold,
    BraceReach,
    BraceWidth,
    MinContact,
    BraceDamage,
    ChargeSpeed,
    Turn,
    BraceBase,
}

impl MeleeField {
    pub fn label(self, language: Language) -> &'static str {
        use MeleeField::*;
        let (en, zh) = match self {
            Damage => ("DAMAGE", "突刺伤害"),
            Reach => ("REACH", "突刺距离"),
            Width => ("HIT RADIUS", "判定半径"),
            Push => ("PUSHBACK", "突刺击退"),
            ThrustTime => ("TIME %", "动作时长（%）"),
            Charge => ("CHARGE S", "蓄力耗时（秒）"),
            MinDamage => ("BASE DAMAGE", "最低伤害"),
            MaxDamage => ("MAX DAMAGE", "满蓄伤害"),
            MinSpeed => ("BASE SPEED", "初始速度"),
            MaxSpeed => ("MAX SPEED", "满蓄速度"),
            MinRange => ("BASE RANGE", "初始距离"),
            MaxRange => ("MAX RANGE", "满蓄距离"),
            ThrowPush => ("PUSHBACK", "投掷击退"),
            Hold => ("RAISE S", "举矛耗时（秒）"),
            BraceReach => ("TIP REACH", "矛尖距离"),
            BraceWidth => ("HIT RADIUS", "判定半径"),
            MinContact => ("MIN SPEED", "最低撞击速度"),
            BraceBase => ("BRACE BASE", "对战架势基础伤害"),
            BraceDamage => ("DAMAGE %", "冲刺伤害（%）"),
            ChargeSpeed => ("RUN SPEED %", "冲刺速度（%）"),
            Turn => ("TURN %", "冲刺转向（%）"),
        };
        language.text(en, zh)
    }

    pub fn limits(self) -> (f32, f32, f32) {
        use MeleeField::*;
        match self {
            BraceBase | Damage | MinDamage | MaxDamage => (1.0, 100.0, 1.0),
            Reach | BraceReach | MinRange | MaxRange => (8.0, 900.0, 1.0),
            Width | BraceWidth => (0.5, 20.0, 0.5),
            Push | ThrowPush => (0.0, 60.0, 1.0),
            ThrustTime => (10.0, 400.0, 5.0),
            Charge | Hold => (0.03, 8.0, 0.05),
            MinSpeed | MaxSpeed | MinContact => (1.0, 1200.0, 5.0),
            BraceDamage | ChargeSpeed => (10.0, 300.0, 5.0),
            Turn => (0.0, 100.0, 1.0),
        }
    }
}

const FIELD_COUNT: usize = 21;

#[derive(Clone, Copy)]
pub struct MeleeProfile {
    modules: [bool; 3],
    values: [f32; FIELD_COUNT],
}

impl MeleeProfile {
    pub fn defaults(kind: WeaponKind) -> Self {
        let spear = kind == WeaponKind::Spear;
        let tip = crate::spear::TIP_FROM_GRIP;
        Self {
            modules: [true, spear, spear],
            values: [
                if spear { 12.0 } else if kind == WeaponKind::Saber { 10.0 } else { 8.0 },
                if spear {
                    (21.0 + tip) * crate::weapon::THRUST_RANGE_SCALE
                } else {
                    DAGGER_REACH
                },
                2.0,
                if spear { 10.0 } else { 8.0 },
                100.0,
                if spear { 1.2 } else { 0.75 },
                if spear { 2.0 } else { 1.0 },
                if spear { 7.0 } else { 4.0 },
                175.0,
                360.0,
                if spear { 105.0 } else { 75.0 },
                if spear { 290.0 } else { 205.0 },
                if spear { 14.0 } else { 6.0 },
                0.22,
                tip + 12.0,
                2.0,
                26.0,
                100.0,
                100.0,
                2.0,
                6.0,
            ],
        }
    }

    pub fn enabled(self, module: Module) -> bool {
        self.modules[module as usize]
    }

    pub fn toggle(&mut self, module: Module) {
        self.modules[module as usize] = !self.modules[module as usize];
    }

    pub fn value(self, field: MeleeField) -> f32 {
        self.values[field as usize]
    }

    pub fn set(&mut self, field: MeleeField, value: f32) {
        if value.is_finite() {
            let (min, max, _) = field.limits();
            let value = value.clamp(min, max);
            let paired = match field {
                MeleeField::MinDamage => Some((MeleeField::MaxDamage, true)),
                MeleeField::MaxDamage => Some((MeleeField::MinDamage, false)),
                MeleeField::MinSpeed => Some((MeleeField::MaxSpeed, true)),
                MeleeField::MaxSpeed => Some((MeleeField::MinSpeed, false)),
                MeleeField::MinRange => Some((MeleeField::MaxRange, true)),
                MeleeField::MaxRange => Some((MeleeField::MinRange, false)),
                _ => None,
            };
            let value = if matches!(
                field,
                MeleeField::Damage | MeleeField::MinDamage | MeleeField::MaxDamage
            ) {
                value.round()
            } else {
                value
            };
            self.values[field as usize] = value;
            if let Some((other, minimum)) = paired {
                let previous = self.value(other);
                self.values[other as usize] = if minimum {
                    previous.max(value)
                } else {
                    previous.min(value)
                };
            }
        }
    }

    pub fn thrust(self) -> MeleeHit {
        use MeleeField::*;
        MeleeHit {
            reach: self.value(Reach),
            width: self.value(Width),
            damage: self.value(Damage) as u8,
            recoil: self.value(Push),
        }
    }
}

#[derive(Clone)]
pub struct WeaponProfiles {
    pub dagger: MeleeProfile,
    pub saber: MeleeProfile,
    pub spear: MeleeProfile,
    names: [String; WeaponKind::ALL.len()],
    attack_sound: [f32; WeaponKind::ALL.len()],
    reload_sound: [f32; WeaponKind::ALL.len()],
    masks: [u16; WeaponKind::ALL.len()],
    attachment_slots: [[bool; ATTACHMENT_SLOTS]; WeaponKind::ALL.len()],
}

impl Default for WeaponProfiles {
    fn default() -> Self {
        Self {
            saber: MeleeProfile::defaults(WeaponKind::Saber),
            dagger: MeleeProfile::defaults(WeaponKind::Dagger),
            spear: MeleeProfile::defaults(WeaponKind::Spear),
            names: std::array::from_fn(|_| String::new()),
            attack_sound: WeaponKind::ALL.map(default_attack_sound),
            reload_sound: WeaponKind::ALL.map(default_reload_sound),
            masks: WeaponKind::ALL.map(initial_attachment_mask),
            attachment_slots: WeaponKind::ALL.map(initial_attachment_slots),
        }
    }
}

fn default_attack_sound(kind: WeaponKind) -> f32 {
    match kind {
        WeaponKind::Dagger | WeaponKind::Saber | WeaponKind::Spear => 120.0,
        WeaponKind::Crossbow => 135.0,
        WeaponKind::Pistol => 310.0,
        WeaponKind::Carbine => 350.0,
        WeaponKind::Rifle => 460.0,
        WeaponKind::Shotgun => 430.0,
        other => match other.asset_index().map(|i| FIREARMS[i].group) {
            Some("pistols") => 300.0,
            Some("smgs") => 310.0,
            Some("shotguns") => 430.0,
            Some("dmrs") => 420.0,
            Some("snipers") => 460.0,
            _ => 360.0,
        },
    }
}

fn default_reload_sound(kind: WeaponKind) -> f32 {
    match kind {
        WeaponKind::Dagger | WeaponKind::Saber | WeaponKind::Spear => 0.0,
        WeaponKind::Crossbow => 95.0,
        WeaponKind::Pistol => 125.0,
        WeaponKind::Rifle => 165.0,
        WeaponKind::Shotgun => 155.0,
        other => match other.asset_index().map(|i| FIREARMS[i].group) {
            Some("pistols") => 125.0,
            Some("shotguns") => 155.0,
            Some("dmrs") => 155.0,
            Some("snipers") => 165.0,
            _ => 145.0,
        },
    }
}

pub(crate) fn default_attachment_slots(kind: WeaponKind) -> [bool; ATTACHMENT_SLOTS] {
    match kind {
        WeaponKind::Dagger | WeaponKind::Saber | WeaponKind::Spear => [false; ATTACHMENT_SLOTS],
        _ => [true; ATTACHMENT_SLOTS],
    }
}

fn initial_attachment_slots(kind: WeaponKind) -> [bool; ATTACHMENT_SLOTS] {
    use WeaponKind::*;
    // [Muzzle, Foregrip, Optic, Magazine, Stock, Tactical]
    match kind {
        Dagger | Saber | Spear => [false; ATTACHMENT_SLOTS],
        S686 => [true, false, true, false, true, false],
        S12K | Akm | Slr | Mk14 => [true, false, true, true, true, true],
        Groza => [true, false, true, true, false, true],
        Pp19Bizon => [true, false, true, false, false, true],
        Mini14 => [true, false, true, true, false, true],
        M16A4 | Mp5 => [true; ATTACHMENT_SLOTS],
        _ => [true; ATTACHMENT_SLOTS],
    }
}

fn initial_attachment_mask(kind: WeaponKind) -> u16 {
    use AttachmentKind::*;
    use WeaponKind::*;
    let forbid = |list: &[AttachmentKind]| list.iter().fold(0u16, |m, a| m | a.bit());
    match kind {
        S686 => forbid(&[MuzzleBrake, Suppressor, FlashHider, Scope4, Scope8]),
        S12K => forbid(&[Scope8]),
        Akm | M16A4 | Mp5 => forbid(&[Choke, Scope8]),
        Groza => forbid(&[MuzzleBrake, FlashHider, Choke, Scope8]),
        Pp19Bizon => forbid(&[Choke, Scope4, Scope8]),
        Mini14 | Slr | Mk14 => forbid(&[Choke]),
        _ => 0,
    }
}

fn weapon_storage_key(kind: WeaponKind) -> String {
    if let Some(idx) = kind.asset_index() {
        let a = &FIREARMS[idx];
        return format!("{}/{}", a.group, a.id);
    }
    match kind {
        WeaponKind::Dagger => "Dagger",
        WeaponKind::Saber => "Saber",
        WeaponKind::Spear => "Spear",
        WeaponKind::Crossbow => "Crossbow",
        WeaponKind::Carbine => "Carbine",
        WeaponKind::Shotgun => "Shotgun",
        _ => kind.label(),
    }
    .to_owned()
}

pub(crate) fn weapon_from_storage_key(key: &str) -> Option<WeaponKind> {
    WeaponKind::ALL
        .into_iter()
        .find(|&kind| weapon_storage_key(kind) == key)
}

fn melee_field_key(field: MeleeField) -> &'static str {
    use MeleeField::*;
    match field {
        Damage => "damage",
        Reach => "reach",
        Width => "width",
        Push => "push",
        ThrustTime => "thrust_time",
        Charge => "charge",
        MinDamage => "min_damage",
        MaxDamage => "max_damage",
        MinSpeed => "min_speed",
        MaxSpeed => "max_speed",
        MinRange => "min_range",
        MaxRange => "max_range",
        ThrowPush => "throw_push",
        Hold => "hold",
        BraceReach => "brace_reach",
        BraceWidth => "brace_width",
        MinContact => "min_contact",
        BraceDamage => "brace_damage",
        ChargeSpeed => "charge_speed",
        Turn => "turn",
        BraceBase => "brace_base",
    }
}

fn melee_profile_to_json(profile: MeleeProfile, include_brace: bool) -> JsonValue {
    let mut entries = vec![
        ("thrust_enabled".into(), JsonValue::Bool(profile.enabled(Module::Thrust))),
        ("throw_enabled".into(), JsonValue::Bool(profile.enabled(Module::Throw))),
    ];
    if include_brace {
        entries.push(("brace_enabled".into(), JsonValue::Bool(profile.enabled(Module::Brace))));
    }
    for module in Module::ALL {
        if !include_brace && module == Module::Brace {
            continue;
        }
        for &field in module.fields() {
            entries.push((
                melee_field_key(field).to_owned(),
                JsonValue::Number(f64::from(profile.value(field))),
            ));
        }
    }
    JsonValue::Object(entries)
}

fn apply_melee_profile_json(profile: &mut MeleeProfile, root: &JsonValue, include_brace: bool) {
    if let Some(b) = root.bool_field("thrust_enabled") {
        profile.modules[Module::Thrust as usize] = b;
    }
    if let Some(b) = root.bool_field("throw_enabled") {
        profile.modules[Module::Throw as usize] = b;
    }
    if include_brace && let Some(b) = root.bool_field("brace_enabled") {
        profile.modules[Module::Brace as usize] = b;
    }
    for module in Module::ALL {
        if !include_brace && module == Module::Brace {
            continue;
        }
        for &field in module.fields() {
            if let Some(v) = root.f32_field(melee_field_key(field)) {
                profile.set(field, v);
            }
        }
    }
}

impl WeaponProfiles {
    pub fn melee(&self, weapon: WeaponKind) -> MeleeProfile {
        match weapon {
            WeaponKind::Dagger => self.dagger,
            WeaponKind::Saber => self.saber,
            WeaponKind::Spear => self.spear,
            _ => unreachable!("melee settings require a melee weapon"),
        }
    }

    pub fn melee_mut(&mut self, weapon: WeaponKind) -> &mut MeleeProfile {
        match weapon {
            WeaponKind::Dagger => &mut self.dagger,
            WeaponKind::Saber => &mut self.saber,
            WeaponKind::Spear => &mut self.spear,
            _ => unreachable!("melee settings require a melee weapon"),
        }
    }

    pub fn name(&self, weapon: WeaponKind, language: Language) -> &str {
        let custom = &self.names[weapon as usize];
        if !custom.is_empty() {
            return custom;
        }
        match weapon {
            WeaponKind::Dagger => language.text("DAGGER", "匕首"),
            WeaponKind::Spear => language.text("SPEAR", "长矛"),
            WeaponKind::Carbine => language.text("CARBINE", "突击步枪"),
            WeaponKind::Shotgun => language.text("SHOTGUN", "霰弹枪"),
            WeaponKind::Frost => language.text("FROST", "霜降"),
            WeaponKind::Rifle => language.text("SNIPER", "狙击枪"),
            WeaponKind::Saber => language.text(weapon.label(), "军刀"),
            WeaponKind::Crossbow => language.text("CROSSBOW", "十字弩"),
            WeaponKind::Pistol => language.text("PISTOL", "手枪"),
            WeaponKind::S686 => "S686",
            WeaponKind::S12K => "S12K",
            WeaponKind::Akm => "AKM",
            WeaponKind::M16A4 => "M16A4",
            WeaponKind::Groza => "Groza",
            WeaponKind::Pp19Bizon => "PP-19 Bizon",
            WeaponKind::Mp5 => "MP5",
            WeaponKind::Mini14 => "Mini 14",
            WeaponKind::Slr => "SLR",
            WeaponKind::Mk14 => "Mk14",
            _ if weapon.label() == "v9" => language.text("V-9 SMG", "V-9 冲锋枪"),
            _ => weapon.label(),
        }
    }

    pub fn set_name(&mut self, weapon: WeaponKind, value: &str) {
        self.names[weapon as usize] = value
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(20)
            .collect();
    }

    pub fn attack_sound(&self, weapon: WeaponKind) -> f32 {
        self.attack_sound[weapon as usize]
    }

    pub fn set_attack_sound(&mut self, weapon: WeaponKind, value: f32) {
        if value.is_finite() {
            self.attack_sound[weapon as usize] = value.clamp(0.0, MAX_ATTACK_SOUND).round();
        }
    }

    pub fn reload_sound(&self, weapon: WeaponKind) -> f32 {
        self.reload_sound[weapon as usize]
    }

    pub fn set_reload_sound(&mut self, weapon: WeaponKind, value: f32) {
        if value.is_finite() {
            self.reload_sound[weapon as usize] = value.clamp(0.0, MAX_RELOAD_SOUND).round();
        }
    }

    pub fn allows(&self, w: WeaponKind, a: AttachmentKind) -> bool {
        default_attachment_slots(w)[a.slot().index()]
            && self.attachment_slot_enabled(w, a.slot())
            && self.masks[w as usize] & a.bit() == 0
    }
    pub fn select_parts(&mut self, w: WeaponKind, slot: AttachmentSlot, chosen: u16) {
        let bits = AttachmentKind::category(slot).fold(0, |m, a| m | a.bit());
        let i = w as usize;
        self.attachment_slots[i][slot.index()] = chosen & bits != 0;
        self.masks[i] = (self.masks[i] & !bits)
            | if chosen & bits == 0 {
                0
            } else {
                bits & !chosen
            };
    }
    pub fn attachment_slots(&self, weapon: WeaponKind) -> [bool; ATTACHMENT_SLOTS] {
        self.attachment_slots[weapon as usize]
    }

    pub fn attachment_slot_enabled(&self, weapon: WeaponKind, slot: AttachmentSlot) -> bool {
        self.attachment_slots[weapon as usize][slot.index()]
    }

    pub fn toggle_attachment_slot(&mut self, weapon: WeaponKind, slot: AttachmentSlot) {
        let idx = slot.index();
        self.attachment_slots[weapon as usize][idx] =
            !self.attachment_slots[weapon as usize][idx];
    }

    pub fn reset_audio_mods(&mut self, weapon: WeaponKind) {
        let idx = weapon as usize;
        let defaults = Self::factory();
        self.attack_sound[idx] = defaults.attack_sound[idx];
        self.reload_sound[idx] = defaults.reload_sound[idx];
        self.reset_parts(weapon);
    }
    pub fn reset_parts(&mut self, weapon: WeaponKind) {
        let defaults = Self::factory();
        let idx = weapon as usize;
        self.masks[idx] = defaults.masks[idx];
        self.attachment_slots[idx] = defaults.attachment_slots[idx];
    }

    pub(crate) fn apply_melee_json(settings: &mut Self, root: &JsonValue) {
        if let Some(obj) = root.get("dagger") {
            apply_melee_profile_json(&mut settings.dagger, obj, false);
        }
        if let Some(obj) = root.get("saber") {
            apply_melee_profile_json(&mut settings.saber, obj, false);
        }
        if let Some(obj) = root.get("spear") {
            apply_melee_profile_json(&mut settings.spear, obj, true);
        }
        if let Some(JsonValue::Object(items)) = root.get("names") {
            for (key, val) in items {
                if let Some(kind) = weapon_from_storage_key(key)
                    && let Some(name) = val.as_str()
                {
                    settings.set_name(kind, name);
                }
            }
        }
        if let Some(JsonValue::Object(items)) = root.get("attack_sound") {
            for (key, val) in items {
                if let Some(kind) = weapon_from_storage_key(key)
                    && let Some(v) = val.as_f32()
                {
                    settings.set_attack_sound(kind, v);
                }
            }
        }
        if let Some(JsonValue::Object(items)) = root.get("reload_sound") {
            for (key, val) in items {
                if let Some(kind) = weapon_from_storage_key(key)
                    && let Some(v) = val.as_f32()
                {
                    settings.set_reload_sound(kind, v);
                }
            }
        }
        if let Some(JsonValue::Object(items)) = root.get("attachment_slots") {
            for (key, val) in items {
                if let Some(kind) = weapon_from_storage_key(key)
                    && let Some(arr) = val.as_array()
                {
                    for (slot, item) in arr.iter().take(ATTACHMENT_SLOTS).enumerate() {
                        if let Some(b) = item.as_bool() {
                            settings.select_parts(
                                kind,
                                AttachmentSlot::ALL
                                    .into_iter()
                                    .find(|p| p.index() == slot)
                                    .unwrap(),
                                if b { u16::MAX } else { 0 },
                            );
                        } else if let Some(values) = item.as_array() {
                            let chosen = AttachmentKind::ALL
                                .into_iter()
                                .filter(|a| {
                                    values.iter().any(|v| v.as_f32() == Some(a.index() as f32))
                                })
                                .fold(0, |m, a| m | a.bit());
                            settings.select_parts(
                                kind,
                                AttachmentSlot::ALL
                                    .into_iter()
                                    .find(|p| p.index() == slot)
                                    .unwrap(),
                                chosen,
                            );
                        }
                    }
                }
            }
        }
    }

    pub fn factory() -> Self {
        let mut settings = Self::default();
        if let Some(raw) = crate::balance::embedded_weapon_json("melee.json")
            && let Some(root) = JsonValue::parse(raw)
        {
            Self::apply_melee_json(&mut settings, &root);
        }
        settings
    }

    pub fn load() -> Self {
        let mut settings = Self::factory();
        if let Ok(config) = fs::read_to_string(settings_dir().join("weapons-v1.cfg")) {
            let mut lines = config.lines();
            for weapon in [WeaponKind::Dagger, WeaponKind::Spear] {
                if let Some(line) = lines.next() {
                    let mut tokens = line.split_whitespace();
                    let melee = settings.melee_mut(weapon);
                    for module in Module::ALL {
                        if let Some(token) = tokens.next() {
                            melee.modules[module as usize] = token == "1";
                        }
                    }
                    melee.modules[Module::Brace as usize] &= weapon == WeaponKind::Spear;
                    for (&field, value) in Module::ALL
                        .iter()
                        .flat_map(|module| module.fields())
                        .zip(tokens)
                    {
                        if let Ok(value) = value.parse() {
                            melee.set(field, value);
                        }
                    }
                }
            }
            for weapon in WeaponKind::ALL.into_iter().take(8) {
                if let Some(name) = lines.next() {
                    settings.set_name(weapon, name);
                }
            }
            for line in lines {
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.len() == 4
                    && parts[0] == "audio"
                    && let Some(kind) = weapon_from_storage_key(parts[1])
                {
                    if let Ok(atk) = parts[2].parse::<f32>() {
                        settings.set_attack_sound(kind, atk);
                    }
                    if let Ok(rel) = parts[3].parse::<f32>() {
                        settings.set_reload_sound(kind, rel);
                    }
                } else if parts.len() == 3
                    && parts[0] == "slots"
                    && let Some(kind) = weapon_from_storage_key(parts[1])
                {
                    for (slot, tok) in parts[2].split_whitespace().take(ATTACHMENT_SLOTS).enumerate()
                    {
                        settings.attachment_slots[kind as usize][slot] = tok == "1";
                    }
                } else if let Some((key, name)) = line.split_once('\t')
                    && let Some(asset) = crate::weapon::FIREARMS
                        .iter()
                        .find(|a| format!("{}/{}", a.group, a.id) == key)
                {
                    settings.set_name(asset.kind, name);
                }
            }
        }
        let json_path = config_weapons_dir().join("melee.json");
        if let Ok(raw) = fs::read_to_string(&json_path)
            && let Some(root) = JsonValue::parse(&raw)
        {
            Self::apply_melee_json(&mut settings, &root);
        }
        settings
    }

    pub fn save(&self) -> io::Result<()> {
        let dir = config_weapons_dir();
        fs::create_dir_all(&dir)?;
        self.to_json().save_changes(&dir.join("melee.json"), &Self::load().to_json())
    }

    pub(crate) fn to_json(&self) -> JsonValue {
        let names = WeaponKind::ALL
            .into_iter()
            .filter_map(|kind| {
                let name = &self.names[kind as usize];
                (!name.is_empty())
                    .then(|| (weapon_storage_key(kind), JsonValue::String(name.clone())))
            })
            .collect();
        let attack_sound = WeaponKind::ALL
            .into_iter()
            .map(|kind| {
                (
                    weapon_storage_key(kind),
                    JsonValue::Number(f64::from(self.attack_sound[kind as usize])),
                )
            })
            .collect();
        let reload_sound = WeaponKind::ALL
            .into_iter()
            .map(|kind| {
                (
                    weapon_storage_key(kind),
                    JsonValue::Number(f64::from(self.reload_sound[kind as usize])),
                )
            })
            .collect();
        let attachment_slots = WeaponKind::ALL
            .into_iter()
            .map(|kind| {
                (
                    weapon_storage_key(kind),
                    JsonValue::Array(
                        self.attachment_slots[kind as usize]
                            .into_iter()
                            .enumerate()
                            .map(|(i, on)| {
                                let parts = AttachmentKind::ALL
                                    .into_iter()
                                    .filter(|a| a.slot().index() == i);
                                if !on
                                    || parts
                                        .clone()
                                        .all(|a| self.masks[kind as usize] & a.bit() == 0)
                                {
                                    JsonValue::Bool(on)
                                } else {
                                    JsonValue::Array(
                                        parts
                                            .filter(|a| self.allows(kind, *a))
                                            .map(|a| JsonValue::Number(a.index() as f64))
                                            .collect(),
                                    )
                                }
                            })
                            .collect(),
                    ),
                )
            })
            .collect();
        JsonValue::Object(vec![
            ("dagger".into(), melee_profile_to_json(self.dagger, false)),
            ("saber".into(), melee_profile_to_json(self.saber, false)),
            ("spear".into(), melee_profile_to_json(self.spear, true)),
            ("names".into(), JsonValue::Object(names)),
            ("attack_sound".into(), JsonValue::Object(attack_sound)),
            ("reload_sound".into(), JsonValue::Object(reload_sound)),
            ("attachment_slots".into(), JsonValue::Object(attachment_slots)),
        ])
    }
}
