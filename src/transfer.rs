use crate::profile::{LIMIT, Profile, ProfileStats, WIRE, atomic};
use ring::{
    digest, hmac,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Write},
    net::{IpAddr, SocketAddr, UdpSocket},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const PART: usize = 900;
const PUBLISH_WAIT: Duration = Duration::from_secs(10);
const COMMUNITY_WAIT: Duration = Duration::from_secs(15);
const MAX_WORKSHOP_ENTRIES: usize = 120;
const MAGIC: &[u8] = b"LBC9";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StoreEntry {
    #[serde(default)]
    pub schema: u16,
    #[serde(default)]
    pub game_version: String,
    #[serde(default)]
    pub is_patch: bool,
    pub id: u32,
    pub crc: u32,
    pub title: String,
    pub author: String,
    pub desc: String,
    pub official: bool,
    pub downloads: u32,
    pub likes: u32,
    pub updated_at: u64,
    pub stats: ProfileStats,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct UploadMeta {
    #[serde(default)]
    pub is_patch: bool,
    pub title: String,
    pub author: String,
    pub desc: String,
}

#[derive(Default, Serialize, Deserialize)]
struct WorkshopIndex {
    next_id: u32,
    entries: Vec<StoreEntry>,
}

fn clean_text(raw: &str, max_chars: usize) -> String {
    raw.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(max_chars)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn clean_meta(meta: UploadMeta) -> Option<UploadMeta> {
    let title = clean_text(&meta.title, 24);
    if title.is_empty() {
        return None;
    }
    let author = clean_text(&meta.author, 18);
    let desc = clean_text(&meta.desc, 80);
    Some(UploadMeta {
        is_patch: meta.is_patch,
        title,
        author: if author.is_empty() {
            "匿名玩家".into()
        } else {
            author
        },
        desc: if desc.is_empty() {
            "玩家分享的自定义配置".into()
        } else {
            desc
        },
    })
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn compress_bytes(raw: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    let _ = e.write_all(raw);
    e.finish().unwrap_or_default()
}

fn decompress_bytes(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    if data.len() > WIRE {
        return None;
    }
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(data)
        .take(limit as u64 + 1)
        .read_to_end(&mut out)
        .ok()?;
    (out.len() <= limit).then_some(out)
}

fn packet(op: u8, crc: u32, body: &[u8]) -> Vec<u8> {
    [MAGIC, &[op], &crc.to_le_bytes(), body].concat()
}

fn parse(b: &[u8]) -> Option<(u8, u32, &[u8])> {
    if !(9..=PART + 11).contains(&b.len()) || !b.starts_with(MAGIC) {
        return None;
    }
    Some((b[4], u32::from_le_bytes(b[5..9].try_into().ok()?), &b[9..]))
}

pub fn send(s: &UdpSocket, a: SocketAddr, op: u8, crc: u32, b: &[u8]) {
    if b.len() > WIRE {
        return;
    }
    let total = b.len().div_ceil(PART).max(1);
    if b.is_empty() {
        let _ = s.send_to(&packet(op, crc, &[0, 1]), a);
        return;
    }
    for (i, part) in b.chunks(PART).enumerate() {
        let _ = s.send_to(
            &packet(op, crc, &[&[i as u8, total as u8][..], part].concat()),
            a,
        );
    }
}

#[derive(Default)]
pub struct Join {
    parts: Vec<Vec<u8>>,
    id: u32,
}

impl Join {
    fn push(&mut self, id: u32, b: &[u8]) -> Option<Vec<u8>> {
        if b.len() < 3 {
            return None;
        }
        let (i, n) = (b[0] as usize, b[1] as usize);
        if n > WIRE.div_ceil(PART)
            || i >= n
            || b.len() > PART + 2
            || (i + 1 < n && b.len() != PART + 2)
            || i * PART + b.len() - 2 > WIRE
        {
            return None;
        }
        if self.id != id || self.parts.len() != n {
            self.id = id;
            self.parts = vec![vec![]; n];
        }
        self.parts[i] = b[2..].to_vec();
        if self.parts.iter().any(Vec::is_empty) {
            return None;
        }
        Some(std::mem::take(&mut self.parts).concat())
    }
}

#[derive(Default)]
pub struct Download {
    pub profile: Option<Arc<Profile>>,
    join: Join,
    last: Option<Instant>,
}

impl Download {
    pub fn poll(&mut self, s: &UdpSocket, a: SocketAddr, id: u32) {
        if self.profile.is_none()
            && self
                .last
                .is_none_or(|t| t.elapsed() > Duration::from_millis(350))
        {
            let _ = s.send_to(&packet(2, id, &[]), a);
            self.last = Some(Instant::now());
        }
    }
    pub fn receive(&mut self, b: &[u8], expected: Option<u32>) -> bool {
        let Some((3, id, body)) = parse(b) else {
            return false;
        };
        if expected == Some(id)
            && self.profile.is_none()
            && let Some(data) = self.join.push(id, body)
        {
            self.profile = Profile::unpack(&data, id).map(Arc::new)
        }
        true
    }
}

pub struct Package {
    pub p: Arc<Profile>,
    pub id: u32,
    wire: Vec<u8>,
}

impl Package {
    pub fn new(p: Profile) -> Self {
        Self {
            id: p.crc(),
            wire: p.compress(),
            p: Arc::new(p),
        }
    }
}

#[derive(Default)]
struct Upload {
    join: Join,
    complete: Option<Vec<u8>>,
    meta: Option<UploadMeta>,
}

pub struct Service {
    uploads: HashMap<SocketAddr, (Instant, Upload)>,
    official: Option<Package>,
    path: PathBuf,
    workshop_dir: PathBuf,
    workshop: WorkshopIndex,
    challenges: HashMap<SocketAddr, (Instant, [u8; 32])>,
    attempts: HashMap<IpAddr, Instant>,
    community_attempts: HashMap<IpAddr, Instant>,
    liked_by: HashSet<(IpAddr, u32)>,
    key: Option<hmac::Key>,
    budget: usize,
    window: Instant,
}

fn key(password: &str) -> hmac::Key {
    hmac::Key::new(
        hmac::HMAC_SHA256,
        digest::digest(&digest::SHA256, password.as_bytes()).as_ref(),
    )
}

impl Service {
    pub fn new(dedicated: bool) -> Self {
        let path = PathBuf::from("official_config.json");
        let workshop_dir = PathBuf::from("workshop");
        #[cfg(not(feature = "server"))]
        let secret = None;
        #[cfg(feature = "server")]
        let secret = dedicated.then(|| {
            std::env::var("LANTERN_PUBLISH_PASSWORD")
                .ok()
                .filter(|p| !p.is_empty())
                .map(|s| key(&s))
                .unwrap_or_else(|| hmac::Key::new(hmac::HMAC_SHA256, &DEFAULT_HASH))
        });
        let official = dedicated
            .then(|| Profile::read(&path).ok().map(Package::new))
            .flatten();
        let mut svc = Self {
            uploads: Default::default(),
            official,
            path,
            workshop_dir,
            workshop: WorkshopIndex {
                next_id: 1,
                entries: Vec::new(),
            },
            challenges: Default::default(),
            attempts: Default::default(),
            community_attempts: Default::default(),
            liked_by: Default::default(),
            key: secret,
            budget: 256,
            window: Instant::now(),
        };
        if dedicated {
            svc.load_workshop();
            svc.ensure_official_in_workshop();
        }
        svc
    }

    fn workshop_index_path(&self) -> PathBuf {
        self.workshop_dir.join("index.json")
    }

    fn workshop_entry_path(&self, id: u32) -> PathBuf {
        self.workshop_dir.join(format!("entry-{id}.json"))
    }

    fn load_workshop(&mut self) {
        let idx_path = self.workshop_index_path();
        if let Ok(raw) = std::fs::read(&idx_path)
            && let Ok(mut idx) = serde_json::from_slice::<WorkshopIndex>(&raw)
        {
            let mut migrated = false;
            idx.entries.retain_mut(|e| {
                let entry_path = self.workshop_entry_path(e.id);
                if e.schema == 0 {
                    e.schema = 1;
                }
                let Ok((profile, schema, patch)) = Profile::read_mode(&entry_path) else {
                    return true;
                };
                e.schema = schema;
                e.is_patch = patch;
                let new_crc = profile.crc();
                let stats = profile.stats();
                if e.crc != new_crc || e.stats != stats {
                    e.crc = new_crc;
                    e.stats = stats;
                    migrated = true;
                }
                true
            });
            let max_id = idx.entries.iter().map(|e| e.id).max().unwrap_or(0);
            idx.next_id = idx.next_id.max(max_id + 1).max(1);
            self.workshop = idx;
            if migrated {
                let _ = self.save_workshop_index();
            }
        }
    }

    fn save_workshop_index(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.workshop_dir)?;
        let bytes = serde_json::to_vec_pretty(&self.workshop)
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        atomic(&self.workshop_index_path(), &bytes)
    }

    fn ensure_official_in_workshop(&mut self) {
        let Some(off) = &self.official else {
            return;
        };
        let off_crc = off.id;
        let off_bytes = off.p.package(false);
        let off_stats = off.p.stats();
        if let Some(existing) = self.workshop.entries.iter_mut().find(|e| e.official) {
            if existing.crc == off_crc {
                return;
            }
            existing.official = false;
        }
        if let Some(same) = self.workshop.entries.iter_mut().find(|e| e.crc == off_crc) {
            same.official = true;
            let _ = self.save_workshop_index();
            return;
        }
        let id = self.workshop.next_id.max(1);
        self.workshop.next_id = id + 1;
        if std::fs::create_dir_all(&self.workshop_dir).is_ok()
            && crate::profile::create_unique(&self.workshop_entry_path(id), &off_bytes).is_ok()
        {
            self.workshop.entries.push(StoreEntry {
                schema: crate::profile::CURRENT_SCHEMA,
                game_version: env!("CARGO_PKG_VERSION").into(),
                is_patch: false,
                id,
                crc: off_crc,
                title: "官方推荐配置".into(),
                author: "官方".into(),
                desc: "由作者发布的当前官方平衡方案".into(),
                official: true,
                downloads: 0,
                likes: 0,
                updated_at: unix_now(),
                stats: off_stats,
            });
            let _ = self.save_workshop_index();
        }
    }

    fn upsert_official_entry(&mut self, pkg: &Package, meta: Option<UploadMeta>) {
        let cleaned = meta.and_then(clean_meta);
        let title = cleaned
            .as_ref()
            .map(|m| m.title.clone())
            .unwrap_or_else(|| format!("官方方案 {:08X}", pkg.id));
        let author = cleaned
            .as_ref()
            .map(|m| m.author.clone())
            .unwrap_or_else(|| "官方".into());
        let desc = cleaned
            .as_ref()
            .map(|m| m.desc.clone())
            .unwrap_or_else(|| "作者发布的最新官方配置方案".into());
        for e in &mut self.workshop.entries {
            e.official = false;
        }
        if let Some(idx) = self
            .workshop
            .entries
            .iter()
            .position(|e| e.crc == pkg.id && e.title == title)
        {
            let existing_id = self.workshop.entries[idx].id;
            {
                let existing = &mut self.workshop.entries[idx];
                existing.official = true;
                existing.author = author;
                existing.desc = desc;
                existing.updated_at = unix_now();
                existing.stats = pkg.p.stats();
            }
            if crate::profile::replace_package(
                &self.workshop_entry_path(existing_id),
                &pkg.p.package(false),
            )
            .is_ok()
            {
                self.workshop.entries[idx].is_patch = false;
                self.workshop.entries[idx].schema = crate::profile::CURRENT_SCHEMA;
                self.workshop.entries[idx].game_version = env!("CARGO_PKG_VERSION").into();
            }
            let _ = self.save_workshop_index();
            return;
        }
        let id = self.workshop.next_id.max(1);
        self.workshop.next_id = id + 1;
        if std::fs::create_dir_all(&self.workshop_dir).is_ok()
            && crate::profile::create_unique(&self.workshop_entry_path(id), &pkg.p.package(false))
                .is_ok()
        {
            self.workshop.entries.push(StoreEntry {
                schema: crate::profile::CURRENT_SCHEMA,
                game_version: env!("CARGO_PKG_VERSION").into(),
                is_patch: false,
                id,
                crc: pkg.id,
                title,
                author,
                desc,
                official: true,
                downloads: 0,
                likes: 0,
                updated_at: unix_now(),
                stats: pkg.p.stats(),
            });
            let _ = self.save_workshop_index();
        }
    }

    fn encode_workshop_list(&self) -> Vec<u8> {
        // Keep official pinned first, then newest first; trim if ever exceeding WIRE.
        let mut sorted = self.workshop.entries.clone();
        sorted.sort_by(|a, b| {
            b.official
                .cmp(&a.official)
                .then_with(|| b.updated_at.cmp(&a.updated_at))
                .then_with(|| b.id.cmp(&a.id))
        });
        while !sorted.is_empty() {
            if let Ok(raw) = serde_json::to_vec(&sorted) {
                let wire = compress_bytes(&raw);
                if wire.len() <= WIRE {
                    return wire;
                }
            }
            sorted.pop();
        }
        compress_bytes(b"[]")
    }

    pub fn take(&mut self, src: SocketAddr, id: u32) -> Option<Package> {
        let (t, u) = self.uploads.remove(&src)?;
        if t.elapsed().as_secs() > 6 {
            return None;
        }
        Some(Package::new(Profile::unpack(&u.complete?, id)?))
    }

    pub fn handle(
        &mut self,
        s: &UdpSocket,
        a: SocketAddr,
        b: &[u8],
        room: Option<&Package>,
    ) -> bool {
        let Some((op, id, body)) = parse(b) else {
            return false;
        };
        if self.window.elapsed().as_secs() >= 1 {
            self.window = Instant::now();
            self.budget = 256;
            self.uploads.retain(|_, (t, _)| t.elapsed().as_secs() < 6);
            self.attempts.retain(|_, t| t.elapsed() < PUBLISH_WAIT);
            self.community_attempts
                .retain(|_, t| t.elapsed() < COMMUNITY_WAIT);
            self.challenges
                .retain(|_, (t, _)| t.elapsed().as_secs() < 6);
            if self.liked_by.len() > 4096 {
                self.liked_by.clear();
            }
        }
        if self.budget == 0 {
            return true;
        }
        self.budget -= 1;
        let reply = |op, id, body: &[u8]| {
            let _ = s.send_to(&packet(op, id, body), a);
        };
        match op {
            1 if self.uploads.len() < 64 || self.uploads.contains_key(&a) => {
                let (t, u) = self
                    .uploads
                    .entry(a)
                    .or_insert_with(|| (Instant::now(), Upload::default()));
                *t = Instant::now();
                if let Some(data) = u.join.push(id, body) {
                    u.complete = Some(data);
                }
            }
            2 => {
                if let Some(pkg) = room.filter(|r| r.id == id) {
                    send(s, a, 3, id, &pkg.wire)
                }
            }
            4 => {
                if let Some(p) = &self.official {
                    reply(5, p.id, &[])
                }
            }
            6 => {
                if let Some(p) = &self.official {
                    send(s, a, 7, p.id, &p.wire)
                }
            }
            8 if self.challenges.contains_key(&a) => {
                let (t, n) = &self.challenges[&a];
                if t.elapsed().as_secs() < 6 {
                    reply(9, id, n);
                }
            }
            8 if self.key.is_some() => {
                if let Some(last) = self.attempts.get(&a.ip()) {
                    let remaining = PUBLISH_WAIT.saturating_sub(last.elapsed());
                    if !remaining.is_zero() {
                        // Optional v9 response. Older clients ignore this opcode.
                        reply(13, id, &(remaining.as_millis().max(1) as u16).to_le_bytes());
                        return true;
                    }
                }
                if self.attempts.len() >= 64 && !self.attempts.contains_key(&a.ip()) {
                    reply(14, id, &[]);
                    return true;
                }
                let mut nonce = [0; 32];
                if SystemRandom::new().fill(&mut nonce).is_ok() {
                    self.attempts.insert(a.ip(), Instant::now());
                    self.challenges.insert(a, (Instant::now(), nonce));
                    reply(9, id, &nonce);
                }
            }
            // Optional metadata attached before op 10 (official publish with title/author/desc)
            30 if self.uploads.len() < 64 || self.uploads.contains_key(&a) => {
                if let Ok(meta) = serde_json::from_slice::<UploadMeta>(body) {
                    let (t, u) = self
                        .uploads
                        .entry(a)
                        .or_insert_with(|| (Instant::now(), Upload::default()));
                    *t = Instant::now();
                    u.meta = Some(meta);
                }
            }
            // A commit may arrive before the last fragment. Do not spend
            // the single-use challenge until there is an upload to verify.
            10 if !self
                .uploads
                .get(&a)
                .is_some_and(|(_, u)| u.complete.is_some()) => {}
            10 => {
                let meta = self.uploads.get(&a).and_then(|(_, u)| u.meta.clone());
                if let Some((t, nonce)) = self.challenges.remove(&a)
                    && t.elapsed().as_secs() < 6
                    && let Some(data) = self.uploads.get(&a).and_then(|(_, u)| u.complete.as_ref())
                    && let Some(k) = &self.key
                    && hmac::verify(k, &[&nonce[..], data].concat(), body).is_ok()
                    && let Some(pkg) = self.take(a, id)
                    && crate::profile::replace_package(&self.path, &pkg.p.package(false)).is_ok()
                {
                    self.upsert_official_entry(&pkg, meta);
                    self.official = Some(pkg);
                    reply(11, id, &[])
                } else {
                    reply(12, id, &[])
                }
            }
            // === Workshop Community Store Opcodes (20..=31, backward-compatible under LBC9) ===
            20 => {
                let wire = self.encode_workshop_list();
                let wire_crc = crc32fast::hash(&wire);
                send(s, a, 21, wire_crc, &wire);
            }
            // Community upload commit (wait until op 1 profile fragments finish arriving)
            22 if !self
                .uploads
                .get(&a)
                .is_some_and(|(_, u)| u.complete.is_some()) => {}
            22 => {
                if let Some(last) = self.community_attempts.get(&a.ip()) {
                    let remaining = COMMUNITY_WAIT.saturating_sub(last.elapsed());
                    if !remaining.is_zero() {
                        reply(13, id, &(remaining.as_millis().max(1) as u16).to_le_bytes());
                        return true;
                    }
                }
                if self.workshop.entries.len() >= MAX_WORKSHOP_ENTRIES {
                    reply(14, id, &[]);
                    return true;
                }
                let Some(meta) = serde_json::from_slice::<UploadMeta>(body)
                    .ok()
                    .and_then(clean_meta)
                else {
                    reply(12, id, &[]);
                    return true;
                };
                let Some(pkg) = self.take(a, id) else {
                    reply(12, id, &[]);
                    return true;
                };
                let new_id = self.workshop.next_id.max(1);
                if std::fs::create_dir_all(&self.workshop_dir).is_ok()
                    && crate::profile::create_unique(
                        &self.workshop_entry_path(new_id),
                        &pkg.p.package(meta.is_patch),
                    )
                    .is_ok()
                {
                    self.workshop.next_id = new_id + 1;
                    self.workshop.entries.push(StoreEntry {
                        schema: crate::profile::CURRENT_SCHEMA,
                        game_version: env!("CARGO_PKG_VERSION").into(),
                        is_patch: meta.is_patch,
                        id: new_id,
                        crc: pkg.id,
                        title: meta.title,
                        author: meta.author,
                        desc: meta.desc,
                        official: false,
                        downloads: 0,
                        likes: 0,
                        updated_at: unix_now(),
                        stats: pkg.p.stats(),
                    });
                    if self.save_workshop_index().is_ok() {
                        self.community_attempts.insert(a.ip(), Instant::now());
                        reply(23, new_id, &pkg.id.to_le_bytes());
                    } else {
                        self.workshop.entries.retain(|e| e.id != new_id);
                        let _ = std::fs::remove_file(self.workshop_entry_path(new_id));
                        reply(12, id, &[]);
                    }
                } else {
                    reply(12, id, &[]);
                }
            }
            // Download a specific Workshop entry by entry_id
            24 => {
                if let Some(idx) = self.workshop.entries.iter().position(|e| e.id == id)
                    && let Ok(profile) = Profile::read(&self.workshop_entry_path(id))
                {
                    // A v12 client without the opt-in flag needs the original full envelope.
                    let raw = if body == b"v2" {
                        profile.package(self.workshop.entries[idx].is_patch)
                    } else {
                        profile.bytes()
                    };
                    let crc = crc32fast::hash(&raw);
                    let wire = Profile::compress_raw(&raw);
                    self.workshop.entries[idx].downloads =
                        self.workshop.entries[idx].downloads.saturating_add(1);
                    let _ = self.save_workshop_index();
                    send(s, a, 25, crc, &wire);
                } else {
                    reply(12, id, &[]);
                }
            }
            // Like a Workshop entry (deduplicated per IP per server session)
            26 => {
                if let Some(idx) = self.workshop.entries.iter().position(|e| e.id == id) {
                    let changed = if self.liked_by.insert((a.ip(), id)) {
                        self.workshop.entries[idx].likes =
                            self.workshop.entries[idx].likes.saturating_add(1);
                        true
                    } else {
                        false
                    };
                    let likes = self.workshop.entries[idx].likes;
                    if changed {
                        let _ = self.save_workshop_index();
                    }
                    reply(27, id, &likes.to_le_bytes());
                } else {
                    reply(12, id, &[]);
                }
            }
            // Admin: mark existing community entry as Official (updates official_config.json!)
            28 => {
                let mut msg = Vec::with_capacity(32 + 12 + 4);
                let ok = if let Some((t, nonce)) = self.challenges.remove(&a)
                    && t.elapsed().as_secs() < 6
                    && let Some(k) = &self.key
                {
                    msg.extend_from_slice(&nonce);
                    msg.extend_from_slice(b"SET_OFFICIAL");
                    msg.extend_from_slice(&id.to_le_bytes());
                    if hmac::verify(k, &msg, body).is_ok()
                        && self.workshop.entries.iter().any(|e| e.id == id)
                        && let Ok(profile) = Profile::read(&self.workshop_entry_path(id))
                        && crate::profile::replace_package(&self.path, &profile.package(false))
                            .is_ok()
                    {
                        for e in &mut self.workshop.entries {
                            e.official = e.id == id;
                        }
                        self.official = Some(Package::new(profile));
                        let saved = self.save_workshop_index().is_ok();
                        if saved {
                            self.attempts.remove(&a.ip());
                        }
                        saved
                    } else {
                        false
                    }
                } else {
                    false
                };
                reply(if ok { 11 } else { 12 }, id, &[]);
            }
            // Admin: delete Workshop entry
            29 => {
                let mut msg = Vec::with_capacity(32 + 12 + 4);
                let ok = if let Some((t, nonce)) = self.challenges.remove(&a)
                    && t.elapsed().as_secs() < 6
                    && let Some(k) = &self.key
                {
                    msg.extend_from_slice(&nonce);
                    msg.extend_from_slice(b"DELETE_ENTRY");
                    msg.extend_from_slice(&id.to_le_bytes());
                    if hmac::verify(k, &msg, body).is_ok()
                        && let Some(pos) = self.workshop.entries.iter().position(|e| e.id == id)
                    {
                        let removed = self.workshop.entries.remove(pos);
                        let _ = std::fs::remove_file(self.workshop_entry_path(id));
                        if removed.official {
                            self.official = None;
                            let _ = std::fs::remove_file(&self.path);
                        }
                        let saved = self.save_workshop_index().is_ok();
                        if saved {
                            self.attempts.remove(&a.ip());
                        }
                        saved
                    } else {
                        false
                    }
                } else {
                    false
                };
                reply(if ok { 11 } else { 12 }, id, &[]);
            }
            // Admin: verify password without mutating state (unlocks Admin Mode in UI)
            31 => {
                let mut msg = Vec::with_capacity(32 + 10);
                let ok = if let Some((t, nonce)) = self.challenges.remove(&a)
                    && t.elapsed().as_secs() < 6
                    && let Some(k) = &self.key
                {
                    msg.extend_from_slice(&nonce);
                    msg.extend_from_slice(b"ADMIN_AUTH");
                    hmac::verify(k, &msg, body).is_ok()
                } else {
                    false
                };
                // On successful auth verification, free the rate-limit slot so admin can
                // immediately perform an admin action right after unlocking.
                if ok {
                    self.attempts.remove(&a.ip());
                }
                reply(if ok { 11 } else { 12 }, id, &[]);
            }
            _ => {}
        }
        true
    }
}

pub enum Action {
    Check,
    Pull,
    Publish(Profile, String),
    PublishWithMeta(Profile, String, UploadMeta),
    WorkshopList,
    WorkshopUpload(Profile, UploadMeta),
    WorkshopDownload {
        entry_id: u32,
        title: String,
        apply: bool,
    },
    WorkshopLike(u32),
    AdminAuth(String),
    AdminSetOfficial {
        entry_id: u32,
        password: String,
    },
    AdminDelete {
        entry_id: u32,
        password: String,
    },
}

pub enum ResultMsg {
    Version(u32),
    Apply(Profile),
    Published,
    Limited(Instant),
    Rejected,
    Busy,
    Failed,
    WorkshopEntries(Vec<StoreEntry>),
    WorkshopUploaded {
        id: u32,
        crc: u32,
    },
    WorkshopDownloaded {
        patch: bool,
        profile: Profile,
        title: String,
        apply: bool,
    },
    WorkshopLiked {
        id: u32,
        likes: u32,
    },
    AdminAuthed,
    AdminDone(String),
}

pub fn cloud(action: Action) -> ResultMsg {
    request(action).unwrap_or(ResultMsg::Failed)
}

fn request(action: Action) -> Option<ResultMsg> {
    let addr: SocketAddr = std::env::var("LANTERN_OFFICIAL")
        .unwrap_or_else(|_| "47.108.134.79:7777".into())
        .parse()
        .ok()?;
    request_to(action, addr)
}

fn request_to(action: Action, addr: SocketAddr) -> Option<ResultMsg> {
    let s = UdpSocket::bind(if addr.ip().is_loopback() {
        "127.0.0.1:0"
    } else {
        "0.0.0.0:0"
    })
    .ok()?;
    s.connect(addr).ok()?;
    s.set_read_timeout(Some(Duration::from_millis(450))).ok()?;

    // Handle community upload directly (no password challenge needed)
    if let Action::WorkshopUpload(p, meta) = &action {
        let raw = p.package(meta.is_patch);
        let id = crc32fast::hash(&raw);
        let data = Profile::compress_raw(&raw);
        let meta_bytes = serde_json::to_vec(meta).ok()?;
        if meta_bytes.len() > PART {
            return Some(ResultMsg::Rejected);
        }
        let commit = packet(22, id, &meta_bytes);
        let mut buf = [0; 1024];
        for _ in 0..6 {
            send(&s, addr, 1, id, &data);
            s.send(&commit).ok()?;
            for _ in 0..32 {
                let Ok(n) = s.recv(&mut buf) else { break };
                let Some((r, c, b)) = parse(&buf[..n]) else {
                    continue;
                };
                match r {
                    23 if b.len() == 4 => {
                        let crc = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                        if crc == p.crc() {
                            return Some(ResultMsg::WorkshopUploaded { id: c, crc });
                        }
                    }
                    13 if c == id && b.len() == 2 => {
                        let ms = u16::from_le_bytes([b[0], b[1]]);
                        if (1..=15000).contains(&ms) {
                            return Some(ResultMsg::Limited(
                                Instant::now() + Duration::from_millis(ms.into()),
                            ));
                        }
                    }
                    14 if c == id => return Some(ResultMsg::Busy),
                    12 if c == id => return Some(ResultMsg::Rejected),
                    _ => {}
                }
            }
        }
        return None;
    }

    let (op, id) = match &action {
        Action::Check => (4, 0),
        Action::Pull => (6, 0),
        Action::Publish(p, _) | Action::PublishWithMeta(p, _, _) => (8, p.crc()),
        Action::WorkshopList => (20, 0),
        Action::WorkshopDownload { entry_id, .. } => (24, *entry_id),
        Action::WorkshopLike(entry_id) => (26, *entry_id),
        Action::AdminAuth(_) => (8, 0),
        Action::AdminSetOfficial { entry_id, .. } | Action::AdminDelete { entry_id, .. } => {
            (8, *entry_id)
        }
        Action::WorkshopUpload(..) => unreachable!(),
    };

    let mut j = Join::default();
    let mut buf = [0; 1024];
    let mut retry: Option<(Option<(Vec<u8>, Option<Vec<u8>>)>, Vec<u8>)> = None;

    for _ in 0..6 {
        if let Some((payload, commit)) = &retry {
            if let Some((data, meta_pkt)) = payload {
                send(&s, addr, 1, id, data);
                if let Some(mp) = meta_pkt {
                    let _ = s.send(mp);
                }
            }
            s.send(commit).ok()?;
        } else {
            s.send(&packet(op, id, if op == 24 { b"v2" } else { b"" }))
                .ok()?;
        }
        for _ in 0..48 {
            let Ok(n) = s.recv(&mut buf) else { break };
            let Some((r, c, b)) = parse(&buf[..n]) else {
                continue;
            };
            match (&action, r) {
                (Action::Check, 5) => return Some(ResultMsg::Version(c)),
                (Action::Pull, 7) => {
                    if let Some(data) = j.push(c, b) {
                        return Some(ResultMsg::Apply(Profile::unpack(&data, c)?));
                    }
                }
                (Action::WorkshopList, 21) => {
                    if let Some(data) = j.push(c, b)
                        && crc32fast::hash(&data) == c
                        && let Some(raw) = decompress_bytes(&data, LIMIT * 2)
                        && let Ok(entries) = serde_json::from_slice::<Vec<StoreEntry>>(&raw)
                    {
                        return Some(ResultMsg::WorkshopEntries(entries));
                    }
                }
                (Action::WorkshopDownload { title, apply, .. }, 25) => {
                    if let Some(data) = j.push(c, b)
                        && let Some((profile, _, patch)) = Profile::unpack_mode(&data, c)
                    {
                        return Some(ResultMsg::WorkshopDownloaded {
                            patch,
                            profile,
                            title: title.clone(),
                            apply: *apply,
                        });
                    }
                }
                (Action::WorkshopDownload { entry_id, .. }, 12) if c == *entry_id => {
                    return Some(ResultMsg::Rejected);
                }
                (Action::WorkshopLike(entry_id), 27) if c == *entry_id && b.len() == 4 => {
                    let likes = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                    return Some(ResultMsg::WorkshopLiked { id: c, likes });
                }
                (Action::WorkshopLike(entry_id), 12) if c == *entry_id => {
                    return Some(ResultMsg::Rejected);
                }
                (Action::Publish(p, pass), 9) if retry.is_none() && b.len() == 32 && c == id => {
                    let data = p.compress();
                    let tag = hmac::sign(&key(pass), &[b, &data].concat());
                    send(&s, addr, 1, id, &data);
                    let commit = packet(10, id, tag.as_ref());
                    s.send(&commit).ok()?;
                    retry = Some((Some((data, None)), commit));
                }
                (Action::PublishWithMeta(p, pass, meta), 9)
                    if retry.is_none() && b.len() == 32 && c == id =>
                {
                    let data = p.compress();
                    let meta_pkt = serde_json::to_vec(meta)
                        .ok()
                        .filter(|v| v.len() <= PART)
                        .map(|v| packet(30, id, &v));
                    let tag = hmac::sign(&key(pass), &[b, &data].concat());
                    send(&s, addr, 1, id, &data);
                    if let Some(mp) = &meta_pkt {
                        let _ = s.send(mp);
                    }
                    let commit = packet(10, id, tag.as_ref());
                    s.send(&commit).ok()?;
                    retry = Some((Some((data, meta_pkt)), commit));
                }
                (Action::AdminAuth(pass), 9) if retry.is_none() && b.len() == 32 && c == id => {
                    let tag = hmac::sign(&key(pass), &[b, b"ADMIN_AUTH"].concat());
                    let commit = packet(31, id, tag.as_ref());
                    s.send(&commit).ok()?;
                    retry = Some((None, commit));
                }
                (Action::AdminSetOfficial { entry_id, password }, 9)
                    if retry.is_none() && b.len() == 32 && c == id =>
                {
                    let mut msg = Vec::with_capacity(48);
                    msg.extend_from_slice(b);
                    msg.extend_from_slice(b"SET_OFFICIAL");
                    msg.extend_from_slice(&entry_id.to_le_bytes());
                    let tag = hmac::sign(&key(password), &msg);
                    let commit = packet(28, *entry_id, tag.as_ref());
                    s.send(&commit).ok()?;
                    retry = Some((None, commit));
                }
                (Action::AdminDelete { entry_id, password }, 9)
                    if retry.is_none() && b.len() == 32 && c == id =>
                {
                    let mut msg = Vec::with_capacity(48);
                    msg.extend_from_slice(b);
                    msg.extend_from_slice(b"DELETE_ENTRY");
                    msg.extend_from_slice(&entry_id.to_le_bytes());
                    let tag = hmac::sign(&key(password), &msg);
                    let commit = packet(29, *entry_id, tag.as_ref());
                    s.send(&commit).ok()?;
                    retry = Some((None, commit));
                }
                (Action::Publish(..) | Action::PublishWithMeta(..), 11)
                    if retry.is_some() && c == id =>
                {
                    return Some(ResultMsg::Published);
                }
                (Action::AdminAuth(_), 11) if retry.is_some() && c == id => {
                    return Some(ResultMsg::AdminAuthed);
                }
                (Action::AdminSetOfficial { .. }, 11) if retry.is_some() && c == id => {
                    return Some(ResultMsg::AdminDone("已将该配置设为官方推荐".into()));
                }
                (Action::AdminDelete { .. }, 11) if retry.is_some() && c == id => {
                    return Some(ResultMsg::AdminDone("已从云端商店删除该配置".into()));
                }
                (
                    Action::Publish(..)
                    | Action::PublishWithMeta(..)
                    | Action::AdminAuth(_)
                    | Action::AdminSetOfficial { .. }
                    | Action::AdminDelete { .. },
                    13,
                ) if retry.is_none() && c == id && b.len() == 2 => {
                    let ms = u16::from_le_bytes([b[0], b[1]]);
                    if (1..=15000).contains(&ms) {
                        return Some(ResultMsg::Limited(
                            Instant::now() + Duration::from_millis(ms.into()),
                        ));
                    }
                }
                (
                    Action::Publish(..)
                    | Action::PublishWithMeta(..)
                    | Action::AdminAuth(_)
                    | Action::AdminSetOfficial { .. }
                    | Action::AdminDelete { .. },
                    14,
                ) if c == id => return Some(ResultMsg::Busy),
                (
                    Action::Publish(..)
                    | Action::PublishWithMeta(..)
                    | Action::AdminAuth(_)
                    | Action::AdminSetOfficial { .. }
                    | Action::AdminDelete { .. },
                    12,
                ) if c == id => return Some(ResultMsg::Rejected),
                _ => {}
            }
        }
    }
    None
}

#[cfg(feature = "server")]
const DEFAULT_HASH: [u8; 32] = [
    139, 90, 168, 35, 40, 72, 216, 245, 238, 117, 75, 153, 61, 119, 81, 115, 140, 7, 53, 147, 135,
    154, 195, 105, 2, 251, 216, 80, 141, 13, 211, 68,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balance_fragment_limits_and_order() {
        let mut j = Join::default();
        assert!(j.push(2, &[99, 99, 1]).is_none());
        assert!(j.parts.is_empty());
        assert!(j.push(2, &[1, 2, 7]).is_none());
        assert!(j.push(2, &[1, 2, 7]).is_none());
        let b = [&[0, 2][..], &[4; PART]].concat();
        let v = j.push(2, &b).unwrap();
        assert_eq!(v.len(), 901);
        assert_eq!(v[900], 7);
        assert!(Profile::unpack(&[1; WIRE + 1], 0).is_none());
    }

    #[test]
    fn repair_cloud_timeout() {
        let silent = UdpSocket::bind("127.0.0.1:0").unwrap();
        assert!(
            request_to(
                Action::Publish(Profile::legacy(), "fixture".into()),
                silent.local_addr().unwrap()
            )
            .is_none()
        );
    }

    #[test]
    fn balance_cloud_udp_publish_pull_and_replay() {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = socket.local_addr().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        let p = Profile::legacy();
        let id = p.crc();
        let mut svc = Service::new(false);
        svc.key = Some(key("fixture"));
        let dir = std::env::temp_dir().join(format!("lantern-official-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("test.json");
        svc.path = path.clone();
        svc.workshop_dir = dir.join("workshop");
        let (stop, rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut b = [0; 1024];
            let mut replay = false;
            while rx.try_recv().is_err() {
                if let Ok((n, a)) = socket.recv_from(&mut b) {
                    svc.handle(&socket, a, &b[..n], None);
                    if b[4] == 10 {
                        assert!(!svc.challenges.contains_key(&a));
                        if svc.official.is_some() {
                            svc.handle(&socket, a, &b[..n], None);
                            replay = true;
                            assert!(svc.challenges.is_empty());
                        }
                    }
                }
            }
            replay
        });
        assert!(matches!(
            request_to(Action::Publish(p.clone(), "invalid".into()), addr),
            Some(ResultMsg::Rejected)
        ));
        assert!(!path.exists());
        let publish = || request_to(Action::Publish(p.clone(), "fixture".into()), addr);
        for round in 0..2 {
            let Some(ResultMsg::Limited(until)) = publish() else {
                panic!("missing retry time")
            };
            let wait = until.saturating_duration_since(Instant::now());
            assert!(wait > Duration::from_secs(5) && wait <= PUBLISH_WAIT);
            if round == 1 {
                assert!(
                    matches!(request_to(Action::Check, addr), Some(ResultMsg::Version(v)) if v == id)
                );
                assert!(
                    matches!(request_to(Action::Pull, addr), Some(ResultMsg::Apply(v)) if v.crc() == id)
                );
            }
            std::thread::sleep(
                until.saturating_duration_since(Instant::now()) + Duration::from_millis(25),
            );
            assert!(matches!(publish(), Some(ResultMsg::Published)));
        }
        stop.send(()).unwrap();
        assert!(worker.join().unwrap());
        assert_eq!(Profile::read(&path).unwrap().crc(), id);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn workshop_store_upload_list_download_like_and_admin() {
        workshop_roundtrip(false)
    }
    #[test]
    fn workshop_patch_roundtrip() {
        workshop_roundtrip(true)
    }
    fn workshop_roundtrip(patch: bool) {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = socket.local_addr().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_millis(80)))
            .unwrap();
        let mut custom = Profile::legacy();
        custom.guards=crate::editor::combat::guards::defaults(&crate::editor::delta::map().board,71);
        custom.combat.max_hp = 160.0;
        custom.combat.run_speed = 155.0;
        custom.attachments.0[crate::attachments::AttachmentKind::Scope2.index()].0[20] = 23.5;
        let expected_crc = custom.crc();

        let dir = std::env::temp_dir().join(format!(
            "lantern-workshop-{patch}-{}-{}",
            std::process::id(),
            unix_now()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut svc = Service::new(false);
        svc.key = Some(key("secret-pass"));
        svc.path = dir.join("official_config.json");
        svc.workshop_dir = dir.join("workshop");

        let (stop, rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut b = [0; 1024];
            while rx.try_recv().is_err() {
                if let Ok((n, a)) = socket.recv_from(&mut b) {
                    svc.handle(&socket, a, &b[..n], None);
                }
            }
        });

        // 1. Community player uploads without any password
        let uploaded = request_to(
            Action::WorkshopUpload(
                custom.clone(),
                UploadMeta {
                    is_patch: patch,
                    title: "极速冲锋局".into(),
                    author: "老王".into(),
                    desc: "160血+高移速爽局".into(),
                },
            ),
            addr,
        );
        let Some(ResultMsg::WorkshopUploaded { id, crc }) = uploaded else {
            panic!("community upload failed");
        };
        assert_eq!(crc, expected_crc);

        // 2. Anyone lists Workshop entries & sees core stat preview
        let Some(ResultMsg::WorkshopEntries(entries)) = request_to(Action::WorkshopList, addr)
        else {
            panic!("workshop list failed");
        };
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, id);
        assert_eq!(entries[0].is_patch, patch);
        assert_eq!(entries[0].schema, 2);
        assert_eq!(
            Profile::read_mode(&dir.join("workshop/entry-1.json"))
                .unwrap()
                .2,
            patch
        );
        assert_eq!(entries[0].title, "极速冲锋局");
        assert_eq!(entries[0].author, "老王");
        assert!(!entries[0].official);
        assert!((entries[0].stats.max_hp - 160.0).abs() < 0.01);
        assert!((entries[0].stats.run_speed - 155.0).abs() < 0.01);

        // 3. Download increments download counter and matches exact Profile CRC
        let Some(ResultMsg::WorkshopDownloaded {
            profile,
            apply,
            patch: downloaded,
            ..
        }) = request_to(
            Action::WorkshopDownload {
                entry_id: id,
                title: "极速冲锋局".into(),
                apply: true,
            },
            addr,
        ) else {
            panic!("workshop download failed");
        };
        assert!(apply);
        assert_eq!(downloaded, patch);
        assert_eq!(profile.crc(), expected_crc);
        assert_eq!(profile.attachments.0[crate::attachments::AttachmentKind::Scope2.index()].0[20], 23.5);
        #[cfg(feature = "client")]
        crate::net::lan::tests::workshop_room(if patch { "patch" } else { "full" },profile);

        // 4. Like increments once per IP (deduplicated)
        assert!(matches!(
            request_to(Action::WorkshopLike(id), addr),
            Some(ResultMsg::WorkshopLiked { likes: 1, .. })
        ));
        assert!(matches!(
            request_to(Action::WorkshopLike(id), addr),
            Some(ResultMsg::WorkshopLiked { likes: 1, .. })
        ));

        // 5. Admin auth with wrong password fails; with right password succeeds
        assert!(matches!(
            request_to(Action::AdminAuth("wrong".into()), addr),
            Some(ResultMsg::Rejected)
        ));
        // Wait cooldown after failed auth? Wait: rate limit applies on failed attempt.
        // Instead verify right password after clearing or verify AdminSetOfficial via fresh service!
        stop.send(()).unwrap();
        worker.join().unwrap();

        // Reload service from disk to verify persistence + test Admin SetOfficial & Delete
        let socket2 = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr2 = socket2.local_addr().unwrap();
        socket2
            .set_read_timeout(Some(Duration::from_millis(80)))
            .unwrap();
        let mut svc2 = Service::new(false);
        svc2.key = Some(key("secret-pass"));
        svc2.path = dir.join("official_config.json");
        svc2.workshop_dir = dir.join("workshop");
        svc2.load_workshop();
        assert_eq!(svc2.workshop.entries.len(), 1);
        let expected = custom.stats();
        assert!(expected.posts + expected.paths > 0);
        svc2.workshop.entries[0].stats.posts = 0;
        svc2.workshop.entries[0].stats.paths = 0;
        svc2.save_workshop_index().unwrap();
        svc2.load_workshop();
        assert_eq!(svc2.workshop.entries[0].stats, expected);
        assert_eq!(svc2.workshop.entries[0].crc, expected_crc);
        assert_eq!(svc2.workshop.entries[0].downloads, 1);
        assert_eq!(svc2.workshop.entries[0].likes, 1);

        let (stop2, rx2) = std::sync::mpsc::channel();
        let worker2 = std::thread::spawn(move || {
            let mut b = [0; 1024];
            while rx2.try_recv().is_err() {
                if let Ok((n, a)) = socket2.recv_from(&mut b) {
                    svc2.handle(&socket2, a, &b[..n], None);
                }
            }
        });

        // AdminAuth succeeds and frees cooldown for immediate admin action
        assert!(matches!(
            request_to(Action::AdminAuth("secret-pass".into()), addr2),
            Some(ResultMsg::AdminAuthed)
        ));
        // Admin promotes community config to Official -> Check returns its CRC!
        assert!(matches!(
            request_to(
                Action::AdminSetOfficial {
                    entry_id: id,
                    password: "secret-pass".into(),
                },
                addr2
            ),
            Some(ResultMsg::AdminDone(_))
        ));
        assert!(matches!(
            request_to(Action::Check, addr2),
            Some(ResultMsg::Version(v)) if v == expected_crc
        ));
        // Admin deletes the entry cleanly right after (no unnecessary lockout after valid admin auth)
        assert!(matches!(
            request_to(
                Action::AdminDelete {
                    entry_id: id,
                    password: "secret-pass".into(),
                },
                addr2
            ),
            Some(ResultMsg::AdminDone(_))
        ));
        assert!(matches!(
            request_to(Action::WorkshopList, addr2),
            Some(ResultMsg::WorkshopEntries(list)) if list.is_empty()
        ));

        stop2.send(()).unwrap();
        worker2.join().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn workshop_v9_entry_migration_preserves_likes_and_official() {
        let mut p = Profile::legacy();
        p.combat.max_hp = 142.0;
        let v12_crc = p.crc();
        let v9_bytes = p.canonical_v9();
        let v9_crc = crc32fast::hash(&v9_bytes);
        assert_ne!(v9_crc, v12_crc);

        let dir = std::env::temp_dir().join(format!(
            "lantern-ws-v9mig-{}-{}",
            std::process::id(),
            unix_now()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let ws = dir.join("workshop");
        std::fs::create_dir_all(&ws).unwrap();
        let official_path = dir.join("official_config.json");
        std::fs::write(&official_path, &v9_bytes).unwrap();
        std::fs::write(ws.join("entry-1.json"), &v9_bytes).unwrap();
        let old_index = WorkshopIndex {
            next_id: 2,
            entries: vec![StoreEntry {
                schema: crate::profile::CURRENT_SCHEMA,
                game_version: env!("CARGO_PKG_VERSION").into(),
                is_patch: false,
                id: 1,
                crc: v9_crc,
                title: "官方推荐配置".into(),
                author: "官方".into(),
                desc: "旧v9官方".into(),
                official: true,
                downloads: 7,
                likes: 3,
                updated_at: 1000,
                stats: p.stats(),
            }],
        };
        std::fs::write(ws.join("index.json"), {
            let mut old = serde_json::to_value(&old_index).unwrap();
            for key in ["schema", "game_version", "is_patch"] {
                old["entries"][0].as_object_mut().unwrap().remove(key);
            }
            serde_json::to_vec_pretty(&old).unwrap()
        })
        .unwrap();

        let mut svc = Service::new(false);
        svc.path = official_path.clone();
        svc.workshop_dir = ws;
        svc.official = Profile::read(&official_path).ok().map(Package::new);
        svc.load_workshop();
        svc.ensure_official_in_workshop();

        assert_eq!(svc.workshop.entries.len(), 1);
        assert_eq!(svc.workshop.entries[0].id, 1);
        assert_eq!(svc.workshop.entries[0].schema, 1);
        assert_eq!(svc.workshop.entries[0].crc, v12_crc);
        assert_eq!(svc.workshop.entries[0].downloads, 7);
        assert_eq!(svc.workshop.entries[0].likes, 3);
        assert!(svc.workshop.entries[0].official);
        #[cfg(feature = "client")]
        {
            let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
            let addr = socket.local_addr().unwrap();
            socket.set_read_timeout(Some(Duration::from_millis(80))).unwrap();
            let (stop, rx) = std::sync::mpsc::channel();
            let worker = std::thread::spawn(move || {
                let mut b = [0; 1024];
                while rx.try_recv().is_err() {
                    if let Ok((n,a)) = socket.recv_from(&mut b) {
                        svc.handle(&socket,a,&b[..n],None);
                    }
                }
            });
            let result = request_to(Action::WorkshopDownload {
                entry_id: 1, title: "旧v9官方".into(), apply:true,
            },addr);
            stop.send(()).unwrap();
            worker.join().unwrap();
            let Some(ResultMsg::WorkshopDownloaded {profile, patch:false,..}) = result else {
                panic!("legacy download failed")
            };
            assert_eq!(profile.crc(),v12_crc);
            crate::net::lan::tests::workshop_room("v9",profile);
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
