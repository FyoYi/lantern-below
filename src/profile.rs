use crate::editor::combat::guards::{self,Post};
thread_local!{static LOCAL: RefCell<Vec<Post>>=const{RefCell::new(Vec::new())};}
pub fn local()->Vec<Post>{ LOCAL.with_borrow(Clone::clone) }
pub fn set_local(v:Vec<Post>){LOCAL.set(v)}
use crate::{
    balance::CombatBalance,
    gun_settings::{Field, Gun, Tuning, gun_json_filename},
    json_io::JsonValue as J,
    training::{TargetField, TargetSettings},
    weapon_settings::WeaponProfiles,
};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ProfileStats {
    #[serde(default)] pub guards:u8,
    #[serde(default)] pub posts:u8,
    #[serde(default)] pub paths:u8,
    pub max_hp: f32,
    pub armor_dur: u32,
    pub armor_dr: [u8; 3],
    pub carbine_dmg: f32,
    pub carbine_int: f32,
    pub sniper_dmg: f32,
    pub saber_dmg: f32,
    pub frag_dmg: f32,
    pub walk_speed: f32,
    pub run_speed: f32,
}

#[derive(Clone)]
pub struct Profile {
    pub guards:Vec<Post>,
    pub combat: CombatBalance,
    pub tuning: Tuning,
    pub weapons: WeaponProfiles,
    pub attachments: crate::attachments::AttachmentProfiles,
    pub targets: TargetSettings,
}
thread_local! {static ACTIVE:RefCell<Option<Arc<Profile>>>=const{RefCell::new(None)};}
pub fn current<T>(f: impl FnOnce(&Profile) -> T) -> Option<T> {
    ACTIVE.with_borrow(|a| a.as_deref().map(f))
}
pub struct Scope(
    Option<Arc<Profile>>,
    std::marker::PhantomData<std::rc::Rc<()>>,
);
impl Drop for Scope {
    fn drop(&mut self) {
        ACTIVE.set(self.0.take());
    }
}
pub fn enter(p: Option<Arc<Profile>>) -> Scope {
    Scope(ACTIVE.replace(p), Default::default())
}
fn guns() -> impl Iterator<Item = Gun> {
    [Gun::Carbine, Gun::Shotgun, Gun::Crossbow]
        .into_iter()
        .chain((0..crate::weapon::FIREARMS.len()).map(Gun::Catalog))
}
// Keep the canonical bytes and CRC of v23 plans authored before naming.
fn guard_json(posts:&[Post])->J {
    let mut value=J::parse(&serde_json::to_string(posts).unwrap()).unwrap();
    if let J::Array(records)=&mut value {
        for record in records {
            if let J::Object(fields)=record {
                fields.retain(|(key,v)|key!="name"||!matches!(v,J::String(name) if name.is_empty()));
            }
        }
    }
    value
}
pub const LIMIT: usize = 65536;
pub const WIRE: usize = 24576;
pub const CURRENT_SCHEMA: u16 = 2;
fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_owned())
}
fn migrate_v1_to_v2(fields: &mut Vec<(String, J)>) {
    // v1 rate was a fallback for both single and automatic fire.
    for gun in guns() {
        let name = gun_json_filename(gun);
        if let Some((_, J::Object(items))) = fields.iter_mut().find(|(key, _)| *key == name)
            && let Some(rate) = items
                .iter()
                .find(|(k, _)| k == "rate")
                .and_then(|(_, v)| v.as_f32())
            && (0.1..=1. / 0.03).contains(&rate)
        {
            for k in ["single_interval", "auto_interval"] {
                if !items.iter().any(|(key, _)| key == k) {
                    items.push((k.into(), J::Number(rate.recip().into())));
                }
            }
        }
    }
    fields.retain(|(k, _)| k != "schema");
    fields.push(("schema".into(), J::Number(2.)));
}
fn decode(data: &[u8]) -> io::Result<(J, u16, bool)> {
    if data.len() > LIMIT {
        return Err(invalid("配置超过 64 KiB"));
    }
    serde_json::from_slice::<serde_json::Value>(data)
        .map_err(|_| invalid("JSON 语法或数值错误"))?;
    let mut root =
        J::parse(std::str::from_utf8(data).unwrap()).ok_or_else(|| invalid("JSON 格式错误"))?;
    fn unique(value: &J) -> bool {
        match value {
            J::Object(entries) => {
                let mut seen = std::collections::HashSet::new();
                entries.iter().all(|(key, v)| seen.insert(key) && unique(v))
            }
            J::Array(items) => items.iter().all(unique),
            _ => true,
        }
    }

    if !unique(&root) {
        return Err(invalid("配置含重复键"));
    }
    let schema = match root.get("schema") {
        None => 1,
        Some(J::Number(n)) if n.fract() == 0. && *n >= 1. => *n as u16,
        _ => return Err(invalid("schema 无效")),
    };
    if schema > CURRENT_SCHEMA {
        return Err(invalid("该配置需要更高版本游戏才可使用"));
    }
    let patch = match root.get("mode") {
        None => false,
        Some(J::String(m)) if m == "full" || m == "patch" => m == "patch",
        _ => return Err(invalid("配置模式无效")),
    };
    let J::Object(fields) = &mut root else {
        return Err(invalid("配置根必须是对象"));
    };
    if !patch
        && !fields.iter().any(|(k, _)| {
            matches!(k.as_str(), "attachments" | "combat" | "melee" | "targets")
                || guns().any(|g| gun_json_filename(g) == *k)
        })
    {
        return Err(invalid("缺少有效配置区段"));
    }
    for v in schema..CURRENT_SCHEMA {
        match v {
            1 => migrate_v1_to_v2(fields),
            _ => return Err(invalid("缺少迁移步骤")),
        }
    }
    Ok((root, schema, patch))
}
// Match only supplied, recognized leaves. Fixed arrays are atomic.
fn valid(input: &J, effective: &J) -> bool {
    match (input, effective) {
        (J::Object(entries), J::Object(_)) => entries.iter().all(|(k, v)| {
            if k == "rate" && effective.get("auto_interval").is_some() {
                return v.as_f32().is_some_and(|x| (0.1..=1. / 0.03).contains(&x));
            }
            effective.get(k).is_none_or(|e| valid(v, e))
        }),
        (J::Array(a), J::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| valid(x, y))
        }
        (J::Number(x), J::Number(y)) => x == y || (y.fract() != 0. && *x as f32 == *y as f32),
        _ => input == effective,
    }
}
impl Profile {
    pub fn legacy() -> Self {
        Self {
            combat: CombatBalance::load(),
            tuning: Tuning::load(),
            weapons: WeaponProfiles::load(),
            attachments: crate::attachments::AttachmentProfiles::load(),
            guards:vec![], targets: TargetSettings::load(),
        }
    }
    pub fn factory() -> Self {
        let mut tuning = Tuning::default();
        for g in guns() {
            *tuning.gun_mut(g) = crate::gun_settings::GunSettings::factory(g);
        }
        Self {
            combat: CombatBalance::factory(),
            tuning,
            weapons: WeaponProfiles::factory(),
            attachments: Default::default(),
            guards:vec![], targets: TargetSettings::default(),
        }
    }
    // Frozen v12 envelope. This is also the effective balance CRC input.
    pub fn bytes(&self) -> Vec<u8> {
        self.tree().to_pretty_string().into_bytes()
    }
    fn tree(&self) -> J {
        let mut t = self.tuning;
        let mut fields = vec![
            ("schema".into(), J::Number(1.)),
            ("combat".into(), self.combat.to_json()),
            ("melee".into(), self.weapons.to_json()),
            ("attachments".into(), self.attachments.json()),
            (
                "targets".into(),
                J::Array(
                    TargetField::ALL
                        .map(|f| J::Number(self.targets.get(f) as f64))
                        .into(),
                ),
            ),
        ];

        if !self.guards.is_empty(){
            fields.push(("guards".into(),guard_json(&self.guards)));
        }
        for g in guns() {
            fields.push((gun_json_filename(g), t.gun_mut(g).to_json()));
        }
        J::Object(fields)
    }
    pub fn package(&self, patch: bool) -> Vec<u8> {
        fn delta(v: &mut J, base: &J) {
            if let J::Object(fields) = v {
                fields.retain_mut(|(k, x)| {
                    let Some(b) = base.get(k) else { return true };
                    if x == b {
                        return false;
                    }

                    delta(x, b);
                    true
                });
            }
        }
        let mut v = self.tree();
        if patch {
            let full = v.clone();
            delta(&mut v, &Self::factory().tree());
            if let J::Object(fields) = &mut v {
                for (key, gun) in fields {
                    if key.ends_with(".json")
                        && let J::Object(items) = gun
                    {
                        // Derived display rate must never overwrite an unchanged fire mode.
                        if full.get(key).is_some_and(|g| {
                            ["auto_enabled", "single_enabled", "burst_enabled"]
                                .iter()
                                .any(|k| g.bool_field(k) == Some(true))
                        }) {
                            items.retain(|(k, _)| k != "rate");
                        }
                    }
                }
            }
        }
        if let J::Object(fields) = &mut v {
            fields.retain(|(k, _)| k != "schema");
            fields.insert(
                0,
                (
                    "mode".into(),
                    J::String(if patch { "patch" } else { "full" }.into()),
                ),
            );
            fields.insert(0, ("schema".into(), J::Number(CURRENT_SCHEMA.into())));
        }
        v.to_pretty_string().into_bytes()
    }
    #[cfg(test)]
    pub(crate) fn canonical_v9(&self) -> Vec<u8> {
        self.canonical(true)
    }
    #[cfg(test)]
    fn canonical(&self, legacy: bool) -> Vec<u8> {
        self.project(legacy, legacy)
    }
    #[cfg(test)]
    fn project(&self, legacy: bool, old_guns: bool) -> Vec<u8> {
        let mut t = self.tuning;
        let mut fields = vec![
            ("schema".into(), J::Number(1.)),
            ("combat".into(), self.combat.to_json()),
            ("melee".into(), self.weapons.to_json()),
            (
                "targets".into(),
                J::Array(
                    TargetField::ALL
                        .map(|f| J::Number(self.targets.get(f) as f64))
                        .into(),
                ),
            ),
        ];
        if !self.guards.is_empty(){
            fields.push(("guards".into(),guard_json(&self.guards)));
        }
        for g in guns() {
            fields.push((
                gun_json_filename(g),
                if old_guns {
                    t.gun_mut(g).legacy_json()
                } else {
                    t.gun_mut(g).to_json()
                },
            ));
        }
        if legacy {
            // Project only the exact v9 shape. Partial new records remain invalid.
            let extra_jsons = [
                "snipers-frost.json",
                "shotguns-s686.json",
                "shotguns-s12k.json",
                "rifles-akm.json",
                "rifles-m16a4.json",
                "rifles-groza.json",
                "smgs-pp19_bizon.json",
                "smgs-mp5.json",
                "dmrs-mini_14.json",
                "dmrs-slr.json",
                "dmrs-mk14.json",
            ];
            let extra_keys = [
                "snipers/frost",
                "shotguns/s686",
                "shotguns/s12k",
                "rifles/akm",
                "rifles/m16a4",
                "rifles/groza",
                "smgs/pp19_bizon",
                "smgs/mp5",
                "dmrs/mini_14",
                "dmrs/slr",
                "dmrs/mk14",
            ];
            fields.retain(|(key, _)| !extra_jsons.contains(&key.as_str()));
            for (key, value) in &mut fields {
                if let J::Object(entries) = value {
                    if key == "combat" {
                        entries.retain(|(k, _)| {
                            !matches!(k.as_str(), "frost_caliber" | "frost_starting_ammo")
                        });
                    } else if key == "melee" {
                        for (_, section) in entries {
                            if let J::Object(map) = section {
                                map.retain(|(k, _)| !extra_keys.contains(&k.as_str()));
                            }
                        }
                    }
                }
            }
        }
        J::Object(fields).to_pretty_string().into_bytes()
    }
    pub fn crc(&self) -> u32 {
        crc32fast::hash(&self.bytes())
    }
    pub fn stats(&self) -> ProfileStats {
        let mut t = self.tuning;
        let carbine = *t.gun_mut(Gun::Carbine);
        let sniper_dmg = crate::weapon::FIREARMS
            .iter()
            .position(|f| f.id == "sniper")
            .map(|idx| t.gun_mut(Gun::Catalog(idx))[Field::Damage])
            .unwrap_or(95.0);
        ProfileStats {
            posts:self.guards.iter().filter(|p|p.zone).count() as u8,paths:self.guards.iter().filter(|p|!p.zone).count() as u8,
            guards: guards::total(&self.guards) as u8, max_hp: self.combat.max_hp,
            armor_dur: self.combat.armor_durability_points[2],
            armor_dr: [
                self.combat.armor_bullet_reduction_pct[1].min(100) as u8,
                self.combat.armor_bullet_reduction_pct[2].min(100) as u8,
                self.combat.armor_bullet_reduction_pct[3].min(100) as u8,
            ],
            carbine_dmg: carbine[Field::Damage],
            carbine_int: carbine[Field::AutoInterval],
            sniper_dmg,
            saber_dmg: self
                .weapons
                .saber
                .value(crate::weapon_settings::MeleeField::Damage),
            frag_dmg: self.combat.frag_max_damage,
            walk_speed: self.combat.walk_speed,
            run_speed: self.combat.run_speed,
        }
    }
    pub fn parse(data: &[u8]) -> Option<Self> {
        Self::checked(data).ok()
    }
    fn checked(data: &[u8]) -> io::Result<Self> {
        Self::overlay(data, Self::factory()).map(|(p, _, _)| p)
    }
    fn overlay(data: &[u8], mut p: Self) -> io::Result<(Self, u16, bool)> {
        let (root, schema, patch) = decode(data)?;
        if let Some(v) = root.get("attachments") {
            p.attachments
                .overlay(v)
                .ok_or_else(|| invalid("配件参数越界"))?;
        }
        if let Some(J::Object(names)) = root.get("melee").and_then(|m| m.get("names")) {
            for (key, value) in names {
                if crate::weapon_settings::weapon_from_storage_key(key).is_some()
                    && !matches!(value,J::String(s) if !s.trim().is_empty())
                {
                    return Err(invalid("武器名称无效"));
                }
            }
        }
        if let Some(v) = root.get("combat") {
            p.combat.apply_json(v)
        }
        if let Some(v) = root.get("melee") {
            WeaponProfiles::apply_melee_json(&mut p.weapons, v)
        }
        for g in guns() {
            if let Some(v) = root.get(&gun_json_filename(g)) {
                let mut v = v.clone();
                if let J::Object(items) = &mut v
                    && items.iter().any(|(k, _)| k == "rate")
                {
                    for key in ["auto_interval", "single_interval"] {
                        if !items.iter().any(|(k, _)| k == key) {
                            items.push((
                                key.into(),
                                p.tuning.gun_mut(g).to_json().get(key).unwrap().clone(),
                            ))
                        }
                    }
                }
                p.tuning.gun_mut(g).apply_json(&v);
            }
        }
        if let Some(J::Array(items)) = root.get("targets") {
            for (f, v) in TargetField::ALL.into_iter().zip(items) {
                if let Some(n) = v.as_f32() {
                    p.targets.set(f, n)
                }
            }
        }
        if let Some(v)=root.get("guards"){
            p.guards=serde_json::from_str(&v.to_pretty_string()).map_err(|_|invalid("守卫格式"))?;
            if !guards::valid_plan(&p.guards){return Err(invalid("布防无效"))}
        }
        let mut effective = p.tree();
        if let J::Object(fields) = &mut effective {
            fields.retain(|(k, _)| k != "schema")
        }
        if !valid(&root, &effective) {
            return Err(invalid("配置字段类型、长度或数值越界"));
        }
        Ok((p, schema, patch))
    }
    pub fn compress(&self) -> Vec<u8> {
        Self::compress_raw(&self.bytes())
    }
    pub fn compress_raw(raw: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        e.write_all(raw).unwrap();
        e.finish().unwrap()
    }
    pub fn unpack(data: &[u8], crc: u32) -> Option<Self> {
        Self::unpack_mode(data, crc).map(|(p, _, _)| p)
    }
    pub fn unpack_mode(data: &[u8], crc: u32) -> Option<(Self, u16, bool)> {
        if data.len() > WIRE {
            return None;
        }
        // Require the checksum trailer and exactly one complete zlib stream.
        let mut out = Vec::with_capacity(LIMIT + 1);
        let mut z = flate2::Decompress::new(true);
        let status = z
            .decompress_vec(data, &mut out, flate2::FlushDecompress::Finish)
            .ok()?;
        if status != flate2::Status::StreamEnd || z.total_in() != data.len() as u64 {
            return None;
        }
        if crc32fast::hash(&out) != crc {
            return None;
        }
        Self::overlay(&out, Self::factory()).ok()
    }
    pub fn read(path: &Path) -> io::Result<Self> {
        Self::read_mode(path).map(|(p, _, _)| p)
    }
    pub fn read_mode(path: &Path) -> io::Result<(Self, u16, bool)> {
        Self::overlay(&read_limited(path)?, Self::factory())
    }
}
fn read_limited(path: &Path) -> io::Result<Vec<u8>> {
    let mut b = Vec::new();
    fs::File::open(path)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut b)?;
    if b.len() > LIMIT {
        return Err(invalid("配置超过 64 KiB"));
    }
    Ok(b)
}
pub fn replace_package(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if path.try_exists()? {
        let old = read_limited(path)?;
        Profile::checked(&old)?;
        if decode(&old)?.1 < CURRENT_SCHEMA {
            let bak = path.with_extension("v1.bak");
            if !bak.try_exists()? || read_limited(&bak)? != old {
                create_unique(&bak, &old)?;
            }
        }
    }
    atomic(path, bytes)
}
pub fn atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension(format!("{}.pending", std::process::id()));
    let mut f = fs::File::create_new(&tmp)?;
    let r = f.write_all(bytes).and_then(|_| f.sync_all());
    drop(f);
    let r = r.and_then(|_| fs::rename(&tmp, path));
    if r.is_err() {
        let _ = fs::remove_file(tmp);
    }
    r
}
// Never truncate an existing file, even if another process wins the race.
pub fn create_unique(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create_new(path)?;
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if result.is_err() {
        fs::remove_file(path)?;
    }
    result
}
pub struct Store(pub PathBuf);
impl Store {
    pub fn path(&self, n: &str) -> io::Result<PathBuf> {
        if n.is_empty()
            || n.trim() != n
            || n.chars().count() > 24
            || !n
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(self.0.join(format!("plan-{n}.json")))
    }
    pub fn list(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.0)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                Some(
                    e.file_name()
                        .to_str()?
                        .strip_prefix("plan-")?
                        .strip_suffix(".json")?
                        .to_owned(),
                )
            })
            .collect();
        names.sort();
        names
    }
    pub fn active(&self) -> Option<String> {
        fs::read_to_string(self.0.join("active.txt")).ok()
    }
    pub fn select(&self, n: &str) -> io::Result<Profile> {
        let p = Profile::read(&self.path(n)?)?;
        atomic(&self.0.join("active.txt"), n.as_bytes())?;
        Ok(p)
    }
    pub fn save(&self, n: &str, p: &Profile, new: bool) -> io::Result<()> {
        let patch =
            !new && self.path(n)?.try_exists()? && decode(&read_limited(&self.path(n)?)?)?.2;
        self.save_as(n, p, new, patch)
    }
    pub fn save_as(&self, n: &str, p: &Profile, new: bool, patch: bool) -> io::Result<()> {
        fs::create_dir_all(&self.0)?;
        let path = self.path(n)?;
        if new {
            return create_unique(&path, &p.package(patch));
        }
        replace_package(&path, &p.package(patch))
    }
    pub fn startup(&self) -> Profile {
        if let Some(n) = self.active()
            && let Ok(path) = self.path(&n)
            && let Ok(p) = Profile::read(&path)
        {
            return p;
        }
        if self.active().is_none()
            && let Ok(p) = self.select("Default")
        {
            return p;
        }
        let p = Profile::legacy();
        for n in
            std::iter::once("Default".to_owned()).chain((1..1000).map(|i| format!("Recovered-{i}")))
        {
            match self.save(&n, &p, true) {
                Ok(()) => {
                    let _ = self.select(&n);
                    break;
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(_) => break,
            }
        }
        p
    }
}
#[test]
fn balance_profile_roundtrip() {
    let p = Profile::legacy();
    let b = p.bytes();
    if let Some(path) = std::env::var_os("LANTERN_AUDIT_OUT") {
        std::fs::write(path, &b).unwrap();
    }
    let q = Profile::unpack(&p.compress(), p.crc()).unwrap();
    assert_eq!(q.bytes(), b);
    let dir = std::env::temp_dir().join(format!("lb-round-{}", std::process::id()));
    let store = Store(dir.clone());
    store.save("A", &p, true).unwrap();
    store.select("A").unwrap();
    assert_eq!(store.startup().bytes(), b);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn frost_v9_active_and_share_migration() {
    let mut original = Profile::legacy();
    original.combat.max_hp = 137.;
    let old = original.canonical(true);
    let dir = std::env::temp_dir().join(format!("lb-frost-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let store = Store(dir.clone());
    let path = store.path("Old").unwrap();
    fs::write(&path, &old).unwrap();
    store.select("Old").unwrap();
    let mut migrated = store.startup();
    assert_eq!(fs::read(&path).unwrap(), old);
    assert_eq!(migrated.canonical(true), old);
    let i = crate::weapon::WeaponKind::Frost.asset_index().unwrap();
    let field = crate::gun_settings::Field::Damage;
    assert_eq!(migrated.tuning.catalog[i][field], 160.);
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&old).unwrap();
    let packed = encoder.finish().unwrap();
    assert_eq!(
        Profile::unpack(&packed, crc32fast::hash(&old))
            .unwrap()
            .bytes(),
        migrated.bytes()
    );
    assert!(Profile::unpack(&packed, 0).is_none());
    migrated.tuning.catalog[i].set(field, 155.);
    store.save("Old", &migrated, false).unwrap();
    assert_eq!(store.startup().bytes(), migrated.bytes());
    let duplicate =
        String::from_utf8(migrated.bytes())
            .unwrap()
            .replacen('{', r#"{"schema":1,"#, 1);
    assert!(Profile::parse(duplicate.as_bytes()).is_none());
    let mut broken: serde_json::Value = serde_json::from_slice(&migrated.bytes()).unwrap();
    broken.as_object_mut().unwrap().remove("snipers-frost.json");
    assert_eq!(
        Profile::parse(&serde_json::to_vec(&broken).unwrap())
            .unwrap()
            .tuning
            .catalog[i][field],
        160.
    );
    assert_eq!(store.startup().bytes(), migrated.bytes());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn gun_lab_profiles() {
    use crate::gun_settings::Field;
    let mut p = Profile::legacy();
    let old = p.project(false, true);
    let q = Profile::parse(&old).unwrap();
    assert_eq!(q.project(false, true), old);
    for g in guns() {
        let gun = p.tuning.gun_mut(g);
        for f in &Field::ALL[33..] {
            gun.set(*f, f.limits().1 * 0.75);
        }
    }
    let q = Profile::unpack(&p.compress(), p.crc()).unwrap();
    assert_eq!(p.bytes(), q.bytes());
    println!(
        "v11 {} v12 {} compressed {}",
        old.len(),
        p.bytes().len(),
        p.compress().len()
    );
}

#[test]
fn schema_safety() {
    for bad in [
        r#"{"combat":{"max_hp":"5"}}"#,
        r#"{"combat":{"run_speed":-1}}"#,
        r#"{"combat":{"max_hp":1e400}}"#,
        r#"{"combat":{"max_hp":NaN}}"#,
        r#"{"combat":{"max_hp":500000}}"#,
        r#"{"carbine.json":{"zoom":4.1}}"#,
        r#"{"carbine.json":{"auto_enabled":1}}"#,
        r#"{"combat":{"x":1,"x":1}}"#,
        r#"{"combat":null}"#,
        r#"{"mode":"xxx","combat":{}}"#,
        r#"{"targets":[1]}"#,
        r#"{"combat":{"foo":2},"schema":0}"#,
    ] {
        assert!(Profile::parse(bad.as_bytes()).is_none(), "{bad}")
    }
    assert!(
        Profile::checked(br#"{"schema":3}"#)
            .err()
            .unwrap()
            .to_string()
            .contains("更高版本")
    );
    assert!(Profile::parse(&vec![0; LIMIT + 1]).is_none());
    let a=Profile::parse(br#"{"combat":{"run_speed":160,"gone":[false,null,{"emoji":"\ud83d\ude03"}]},"melee":{"gone":1},"carbine.json":{"damage":18},"deleted":1}"#).unwrap();
    assert_eq!(a.tuning.carbine[Field::Damage], 18.);
    assert_eq!(a.combat.run_speed, 160.);
    assert_eq!(a.tuning.shotgun[Field::MuzzleSpread], 20.);
    let patch = a.package(true);
    let raw: serde_json::Value = serde_json::from_slice(&patch).unwrap();
    assert_eq!(raw.as_object().unwrap().len(), 4);
    assert_eq!(Profile::parse(&patch).unwrap().crc(), a.crc());
    assert_eq!(Profile::parse(&a.package(false)).unwrap().crc(), a.crc());
}
#[test]
fn backup_guard() {
    let dir = std::env::temp_dir().join(format!("lb-backup-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let store = Store(dir.clone());
    let path = store.path("A").unwrap();
    let bak = path.with_extension("v1.bak");
    let old = br#"{"schema":1,"combat":{"max_hp":179}}"#;
    fs::write(&path, old).unwrap();
    let p = store.select("A").unwrap();
    assert_eq!(fs::read(&path).unwrap(), old);
    assert!(!bak.exists());
    fs::write(&bak, b"different").unwrap();
    assert!(store.save("A", &p, false).is_err());
    assert_eq!(fs::read(&path).unwrap(), old);
    fs::remove_file(&bak).unwrap();
    store.save("A", &p, false).unwrap();
    store.save("A", &p, false).unwrap();
    assert_eq!(fs::read(&bak).unwrap(), old);
    assert_eq!(decode(&fs::read(&path).unwrap()).unwrap().1, 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn patch_tracks_new_defaults_and_scope() {
    let mut p = Profile::factory();
    p.combat.max_hp = 200.;
    p.combat.run_speed = 160.;
    p.tuning.carbine.set(Field::AutoInterval, 0.25);
    let patch = p.package(true);
    let v: serde_json::Value = serde_json::from_slice(&patch).unwrap();
    assert_eq!(v["carbine.json"].as_object().unwrap().len(), 1);
    let mut future = Profile::factory();
    future.tuning.shotgun.set(Field::Damage, 21.);
    future.tuning.carbine.set(Field::SingleInterval, 0.8);
    let (q, _, _) = Profile::overlay(&patch, future.clone()).unwrap();
    assert_eq!(q.tuning.shotgun[Field::Damage], 21.);
    assert_eq!(q.tuning.carbine[Field::SingleInterval], 0.8);
    let (full, _, _) = Profile::overlay(&p.package(false), future).unwrap();
    assert_eq!(full.crc(), p.crc());
    let _local = enter(Some(Arc::new(p.clone())));
    {
        let _room = enter(Some(Arc::new(q.clone())));
        assert_eq!(current(Profile::crc), Some(q.crc()));
    }
    assert_eq!(current(Profile::crc), Some(p.crc()));
}

#[test]
fn legacy_rate_and_embedded_data() {
    let p = Profile::parse(br#"{"carbine.json":{"rate":4,"single_interval":0.4}}"#).unwrap();
    assert_eq!(p.tuning.carbine[Field::AutoInterval], 0.25);
    assert_eq!(p.tuning.carbine[Field::SingleInterval], 0.4);
    let p = Profile::factory();
    assert_eq!(
        (
            p.combat.run_speed,
            p.combat.frag_max_damage,
            p.tuning.carbine[Field::Damage]
        ),
        (132., 80., 15.)
    );
    assert_eq!(Profile::parse(&p.package(true)).unwrap().bytes(), p.bytes());
    #[cfg(feature = "client")]
    assert!(crate::editor::preset::load(0).is_ok());
}

#[test]
fn compressed_frame_integrity() {
    let p = Profile::factory();
    let mut packet = p.compress();
    let crc = p.crc();
    assert!(Profile::unpack(&packet, crc).is_some());
    assert!(Profile::unpack(&packet[..packet.len() - 1], crc).is_none());
    packet.push(0);
    assert!(Profile::unpack(&packet, crc).is_none());
}

#[test]
fn attachment_migration_crc_and_room_scope() {
    use crate::attachments::{AttachmentKind as A, AttachmentProfiles};
    let mut p = Profile::factory();
    let legacy = p.canonical(false);
    assert_eq!(Profile::parse(&legacy).unwrap().attachments, p.attachments);
    let mut disk = AttachmentProfiles::default();
    for row in disk.0.iter_mut() {
        row.0.fill(1.);
    }
    disk.overlay(&J::parse(include_str!("../config/attachments.json")).unwrap())
        .unwrap();
    assert_eq!(disk, p.attachments);
    let partial = Profile::parse(
        br#"{"attachments":{"Laser":{"zoom_delta":-0.35}},"carbine.json":{"damage":18}}"#,
    )
    .unwrap();
    assert_eq!(partial.tuning.carbine[Field::Damage], 18.);
    assert_eq!(partial.attachments.0[15], p.attachments.0[15]);
    assert_eq!(partial.attachments.0[9].0[22], -0.35);
    let before = A::Laser.tuning();
    let crc = p.crc();
    for a in A::ALL {
        for i in 0..26 {
            let v = p.attachments.0[a.index()].0[i];
            p.attachments.0[a.index()].0[i] = if v == 0. { 0.125 } else { 0. };
        }
    }
    assert_ne!(crc, p.crc());
    for patch in [true, false] {
        let bytes = p.package(patch);
        let q = Profile::unpack(&Profile::compress_raw(&bytes), crc32fast::hash(&bytes)).unwrap();
        assert_eq!(q.attachments, p.attachments);
        assert_eq!(q.crc(), p.crc());
        let _guard = enter(Some(Arc::new(q)));
        assert_eq!(A::Laser.tuning(), p.attachments.0[9]);
    }
    assert_eq!(A::Laser.tuning(), before);
}
