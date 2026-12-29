//! Optional directory for v25. Padded requests bound the reply to one
//! datagram no larger than the request. No game or session data on this wire.
use bincode::Options;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    hash::{BuildHasher, RandomState},
    net::SocketAddr,
    time::{Duration, Instant},
};

const QUERY: &[u8; 4] = b"LRQC";
const REPLY: &[u8; 4] = b"LRPC";
const SIZE: usize = 1024;
const PAGE: usize = 12;
const MAX_ROOMS: usize = 32usize.pow(4) + 1; // four base32 digits plus fallback

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum State {
    Open,
    HumanLimit,
    Full,
    Playing,
    Finished,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub host:String,
    pub code: String,
    pub players: u8,
    pub spectators: u8,
    pub capacity: u8,
    pub bots: u8,
    pub survival: bool,
    pub control_point: bool,
    pub frost: bool,
    pub custom: bool,
    pub map_players: u8,
    pub state: State,
}

impl Entry {
    pub const fn is_training(&self) -> bool {
        self.survival && self.control_point
    }

    pub const fn is_survival(&self) -> bool {
        self.survival && !self.control_point
    }

    pub const fn is_control_point(&self) -> bool {
        !self.survival && self.control_point
    }
}

#[derive(Serialize, Deserialize)]
struct Batch {
    id: u64,
    generation: u64,
    offset: u32,
    total: u32,
    entries: Vec<Entry>,
}

fn request(id: u64, generation: u64, offset: u32) -> [u8; SIZE] {
    let mut bytes = [0; SIZE];
    bytes[..4].copy_from_slice(QUERY);
    bytes[4..12].copy_from_slice(&id.to_le_bytes());
    bytes[12..20].copy_from_slice(&generation.to_le_bytes());
    bytes[20..24].copy_from_slice(&offset.to_le_bytes());
    bytes
}

#[derive(Default)]
pub(crate) struct Index {
    snapshots: VecDeque<(Instant, u64, Vec<Entry>)>,
    rates: HashMap<SocketAddr, u16>,
    window: Option<Instant>,
    count: u16,
}

impl Index {
    pub fn allow(&mut self, src: SocketAddr, cost: u16) -> bool {
        if self
            .window
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            self.rates.clear();
            self.window = Some(Instant::now());
            self.count = 0;
        }
        if self.count + cost > 1024 || self.rates.len() >= 1024 {
            return false;
        }
        let n = self.rates.entry(src).or_default();
        if *n + cost > 64 {
            return false;
        }
        *n += cost;
        self.count += cost;
        true
    }
    pub fn query(bytes: &[u8]) -> bool {
        bytes.starts_with(QUERY)
    }
    pub fn answer(
        &mut self,
        src: SocketAddr,
        bytes: &[u8],
        rooms: impl FnOnce() -> Vec<Entry>,
    ) -> Option<Vec<u8>> {
        if bytes.len() != SIZE || !Self::query(bytes) || bytes[24..].iter().any(|b| *b != 0) {
            return None;
        }
        let id = u64::from_le_bytes(bytes[4..12].try_into().ok()?);
        let generation = u64::from_le_bytes(bytes[12..20].try_into().ok()?);
        let offset = u32::from_le_bytes(bytes[20..24].try_into().ok()?);
        let start = offset as usize;
        if !start.is_multiple_of(PAGE)
            || start >= MAX_ROOMS
            || (generation == 0) != (start == 0)
            || !self.allow(src, 1)
        {
            return None;
        }
        // Share immutable versions across readers. Creation and removal during
        // pagination appear together on the next refresh.
        while self
            .snapshots
            .front()
            .is_some_and(|s| s.0.elapsed() > Duration::from_secs(90))
        {
            self.snapshots.pop_front();
        }
        let (_, version, all) = if generation == 0 {
            if self
                .snapshots
                .back()
                .is_none_or(|s| s.0.elapsed() >= Duration::from_millis(250))
            {
                let mut entries = rooms();
                entries.sort_unstable_by(|a, b| a.code.cmp(&b.code));
                if let Some((time, _, previous)) = self.snapshots.back_mut()
                    && *previous == entries
                {
                    *time = Instant::now();
                } else {
                    self.snapshots.push_back((Instant::now(), nonce(), entries));
                }
            }
            self.snapshots.back()?
        } else {
            self.snapshots.iter().rev().find(|s| s.1 == generation)?
        };
        if start > 0 && start >= all.len() {
            return None;
        }
        let page = Batch {
            id,
            generation: *version,
            offset,
            total: all.len() as u32,
            entries: all[start..(start + PAGE).min(all.len())].to_vec(),
        };
        let mut response = REPLY.to_vec();
        bincode::serialize_into(&mut response, &page).ok()?;
        (response.len() <= SIZE).then_some(response)
    }
}
fn nonce() -> u64 {
    RandomState::new().hash_one(Instant::now()).max(1)
}

#[derive(Default, PartialEq, Debug, Clone, Copy)]
pub enum Status {
    #[default]
    Connecting,
    Loading,
    Ready,
    Timeout,
    Offline,
}

struct Fetch {
    id: u64,
    generation: u64,
    total: u32,
    entries: Vec<Entry>,
    sent: Option<Instant>,
    attempts: u8,
}

#[derive(Default)]
pub(crate) struct Browser {
    pub status: Status,
    fetch: Option<Fetch>,
    next_refresh: Option<Instant>,
}
impl Browser {
    pub fn refresh(&mut self) {
        self.status = Status::Loading;
        self.fetch = Some(Fetch {
            id: nonce(),
            generation: 0,
            total: 0,
            entries: vec![],
            sent: None,
            attempts: 0,
        });
    }
    // Recent changes can race the server's short shared snapshot window.
    pub fn refresh_after_change(&mut self) {
        self.fetch = None;
        self.next_refresh = Some(Instant::now() + Duration::from_millis(300));
        self.status = Status::Loading;
    }
    pub fn tick(&mut self) -> Option<[u8; SIZE]> {
        if self.fetch.is_none() && self.next_refresh.is_none_or(|t| Instant::now() >= t) {
            self.refresh()
        }
        let f = self.fetch.as_mut()?;
        if f.sent
            .is_some_and(|t| t.elapsed() < Duration::from_millis(650))
        {
            return None;
        }
        if f.attempts == 4 {
            self.status = Status::Timeout;
            self.fetch = None;
            self.next_refresh = Some(Instant::now() + Duration::from_secs(3));
            return None;
        }
        f.sent = Some(Instant::now());
        f.attempts += 1;
        Some(request(f.id, f.generation, f.entries.len() as u32))
    }
    pub fn reply(bytes: &[u8]) -> bool {
        bytes.starts_with(REPLY)
    }
    pub fn accept(&mut self, bytes: &[u8]) -> Option<Vec<Entry>> {
        let f = self.fetch.as_mut()?;
        if bytes.len() > SIZE || f.sent.is_none() {
            return None;
        }
        let b: Batch = bincode::options()
            .with_fixint_encoding()
            .with_limit(SIZE as u64)
            .reject_trailing_bytes()
            .deserialize(bytes.strip_prefix(REPLY)?)
            .ok()?;
        let total = b.total as usize;
        if b.id != f.id
            || b.generation == 0
            || b.offset as usize != f.entries.len()
            || total > MAX_ROOMS
            || (f.generation != 0 && (b.generation != f.generation || b.total != f.total))
            || b.entries.len() != PAGE.min(total.checked_sub(f.entries.len())?)
        {
            return None;
        }
        let mut prev = f.entries.last().map_or("", |e| &*e.code);
        for e in &b.entries {
            if e.code.len() != 4
                || !e
                    .code
                    .bytes()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                || e.code.as_str() <= prev
            {
                return None;
            }
            prev = &e.code;
        }
        f.entries.extend(b.entries);
        f.generation = b.generation;
        f.total = b.total;
        f.sent = None;
        f.attempts = 0;
        if f.entries.len() != total {
            return None;
        }
        self.status = Status::Ready;
        self.next_refresh = Some(Instant::now() + Duration::from_secs(3));
        Some(self.fetch.take()?.entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rooms(count: usize) -> Vec<Entry> {
        (0..count)
            .rev()
            .map(|i| Entry {host:"River".into(),
                code: format!("{i:04}"),
                players: 1,
                spectators: 0,
                capacity: 8,
                bots: 2,
                survival: false,
                control_point: false,
                frost:false,custom: false,
                map_players: 8,
                state: State::Open,
            })
            .collect()
    }
    #[test]
    fn server_rooms_snapshot_retry_and_reordering() {
        let src = "127.0.0.1:7".parse().unwrap();
        let mut index = Index::default();
        let mut browser = Browser::default();
        let q = browser.tick().unwrap();
        let first = index.answer(src, &q, || rooms(30)).unwrap();
        assert!(first.len() <= SIZE);
        assert!(browser.accept(&first).is_none());
        let page2 = browser.tick().unwrap();
        assert!(browser.accept(&first).is_none());
        let second = index.answer(src, &page2, || panic!()).unwrap();
        index.snapshots.back_mut().unwrap().0 -= Duration::from_secs(1);
        let replacement = index.answer(src, &request(9, 0, 0), || rooms(1)).unwrap();
        assert!(browser.accept(&replacement).is_none());
        browser.fetch.as_mut().unwrap().sent = Some(Instant::now() - Duration::from_secs(1));
        assert_eq!(browser.tick().unwrap(), page2);
        assert!(browser.accept(&second).is_none());
        let page3 = browser.tick().unwrap();
        assert!(browser.accept(&second).is_none());
        let last = index.answer(src, &page3, || panic!()).unwrap();
        let all = browser.accept(&last).unwrap();
        assert_eq!(all, rooms(30).into_iter().rev().collect::<Vec<_>>());
        browser.refresh();
        let fresh = browser.tick().unwrap();
        assert!(browser.accept(&first).is_none());
        assert_eq!(
            browser
                .accept(&index.answer(src, &fresh, || panic!()).unwrap())
                .unwrap(),
            rooms(1)
        );
    }
    #[test]
    fn server_rooms_rejects_short_invalid_and_excess_queries() {
        let src = "127.0.0.1:7".parse().unwrap();
        let mut index = Index::default();
        for bytes in [
            &request(1, 0, 0)[..32],
            &request(1, 1, 1),
            &request(1, 0, 32),
            &request(1, 1, u32::MAX),
        ] {
            assert!(index.answer(src, bytes, || panic!()).is_none());
        }
        for _ in 0..64 {
            assert!(index.allow(src, 1));
        }
        assert!(!index.allow(src, 1));
    }
}
