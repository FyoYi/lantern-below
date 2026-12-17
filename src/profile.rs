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
    pub combat: CombatBalance,
    pub tuning: Tuning,
    pub weapons: WeaponProfiles,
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
pub const LIMIT: usize = 65536;
pub const WIRE: usize = 24576;
impl Profile {
    pub fn legacy() -> Self {
        Self {
            combat: CombatBalance::load(),
            tuning: Tuning::load(),
            weapons: WeaponProfiles::load(),
            targets: TargetSettings::load(),
        }
    }
    pub fn bytes(&self) -> Vec<u8> {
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
        for g in guns() {
            fields.push((gun_json_filename(g), t.gun_mut(g).to_json()));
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
            max_hp: self.combat.max_hp,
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
        if data.len() > LIMIT {
            return None;
        }
        let raw: serde_json::Value = serde_json::from_slice(data).ok()?;
        let root = J::parse(std::str::from_utf8(data).ok()?)?;
        let mut p = Self {
            combat: CombatBalance::factory(),
            tuning: Tuning::default(),
            weapons: WeaponProfiles::factory(),
            targets: TargetSettings::default(),
        };
        p.combat.apply_json(root.get("combat")?);
        WeaponProfiles::apply_melee_json(&mut p.weapons, root.get("melee")?);
        for g in guns() {
            p.tuning
                .gun_mut(g)
                .apply_json(root.get(&gun_json_filename(g))?);
        }
        for (f, v) in TargetField::ALL
            .into_iter()
            .zip(root.get("targets")?.as_array()?)
        {
            p.targets.set(f, v.as_f32()?);
        }
        let canonical: serde_json::Value = serde_json::from_slice(&p.bytes()).ok()?;
        (canonical == raw).then_some(p)
    }
    pub fn compress(&self) -> Vec<u8> {
        let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        e.write_all(&self.bytes()).unwrap();
        e.finish().unwrap()
    }
    pub fn unpack(data: &[u8], crc: u32) -> Option<Self> {
        if data.len() > WIRE {
            return None;
        }
        let mut out = Vec::new();
        flate2::read::ZlibDecoder::new(data)
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut out)
            .ok()?;
        if crc32fast::hash(&out) != crc {
            return None;
        }
        Self::parse(&out).filter(|p| p.crc() == crc)
    }
    pub fn read(path: &Path) -> io::Result<Self> {
        let mut b = Vec::new();
        fs::File::open(path)?
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut b)?;
        Self::parse(&b).ok_or(io::ErrorKind::InvalidData.into())
    }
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
        fs::create_dir_all(&self.0)?;
        let path = self.path(n)?;
        if new {
            return create_unique(&path, &p.bytes());
        }
        atomic(&path, &p.bytes())
    }
    pub fn startup(&self) -> Profile {
        if let Some(n) = self.active()
            && let Ok(path) = self.path(&n)
            && let Ok(p) = Profile::read(&path)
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
