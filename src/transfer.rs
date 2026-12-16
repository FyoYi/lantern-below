use crate::profile::{Profile, WIRE, atomic};
use ring::{
    digest, hmac,
    rand::{SecureRandom, SystemRandom},
};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr, UdpSocket},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
const PART: usize = 900;
const PUBLISH_WAIT: Duration = Duration::from_secs(10);
const MAGIC: &[u8] = b"LBC9";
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
    for (i, part) in b.chunks(PART).enumerate() {
        let _ = s.send_to(
            &packet(
                op,
                crc,
                &[&[i as u8, b.len().div_ceil(PART) as u8][..], part].concat(),
            ),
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
}
pub struct Service {
    uploads: HashMap<SocketAddr, (Instant, Upload)>,
    official: Option<Package>,
    path: PathBuf,
    challenges: HashMap<SocketAddr, (Instant, [u8; 32])>,
    attempts: HashMap<IpAddr, Instant>,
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
        Self {
            uploads: Default::default(),
            official: dedicated
                .then(|| Profile::read(&path).ok().map(Package::new))
                .flatten(),
            path,
            challenges: Default::default(),
            attempts: Default::default(),
            key: secret,
            budget: 256,
            window: Instant::now(),
        }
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
            self.challenges
                .retain(|_, (t, _)| t.elapsed().as_secs() < 6);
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
                let (_, u) = self
                    .uploads
                    .entry(a)
                    .or_insert_with(|| (Instant::now(), Upload::default()));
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
            // A commit may arrive before the last fragment. Do not spend
            // the single-use challenge until there is an upload to verify.
            10 if !self
                .uploads
                .get(&a)
                .is_some_and(|(_, u)| u.complete.is_some()) => {}
            10 => {
                if let Some((t, nonce)) = self.challenges.remove(&a)
                    && t.elapsed().as_secs() < 6
                    && let Some(data) = self.uploads.get(&a).and_then(|(_, u)| u.complete.as_ref())
                    && let Some(k) = &self.key
                    && hmac::verify(k, &[&nonce[..], data].concat(), body).is_ok()
                    && let Some(pkg) = self.take(a, id)
                    && atomic(&self.path, &pkg.p.bytes()).is_ok()
                {
                    self.official = Some(pkg);
                    reply(11, id, &[])
                } else {
                    reply(12, id, &[])
                }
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
}
pub enum ResultMsg {
    Version(u32),
    Apply(Profile),
    Published,
    Limited(Instant),
    Rejected,
    Busy,
    Failed,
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
    let (op, id) = match &action {
        Action::Check => (4, 0),
        Action::Pull => (6, 0),
        Action::Publish(p, _) => (8, p.crc()),
    };
    let mut j = Join::default();
    let mut buf = [0; 1024];
    let mut retry: Option<(Vec<u8>, Vec<u8>)> = None;
    for _ in 0..6 {
        if let Some((data, commit)) = &retry {
            send(&s, addr, 1, id, data);
            s.send(commit).ok()?;
        } else {
            s.send(&packet(op, id, &[])).ok()?;
        }
        for _ in 0..32 {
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
                (Action::Publish(p, pass), 9) if retry.is_none() && b.len() == 32 && c == id => {
                    let data = p.compress();
                    let tag = hmac::sign(&key(pass), &[b, &data].concat());
                    send(&s, addr, 1, id, &data);
                    let commit = packet(10, id, tag.as_ref());
                    s.send(&commit).ok()?;
                    retry = Some((data, commit));
                }
                (Action::Publish(..), 11) if retry.is_some() && c == id => {
                    return Some(ResultMsg::Published);
                }
                (Action::Publish(..), 13) if retry.is_none() && c == id && b.len() == 2 => {
                    let ms = u16::from_le_bytes([b[0], b[1]]);
                    if (1..=10000).contains(&ms) {
                        return Some(ResultMsg::Limited(
                            Instant::now() + Duration::from_millis(ms.into()),
                        ));
                    }
                }
                (Action::Publish(..), 14) if c == id => return Some(ResultMsg::Busy),
                (Action::Publish(..), 12) if c == id => return Some(ResultMsg::Rejected),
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
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("test.json");
        svc.path = path.clone();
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
                    matches!(request_to(Action::Check,addr),Some(ResultMsg::Version(v)) if v==id)
                );
                assert!(
                    matches!(request_to(Action::Pull,addr),Some(ResultMsg::Apply(v)) if v.crc()==id)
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
}
