//! Discovery runs on the game port. A reply never carries a destination or player name.
use super::protocol::{PROTOCOL_VERSION, RoomSummary};
use std::net::{Ipv4Addr, SocketAddr};

pub const CLOSED: &str = "房主已离开，局域网房间已关闭";
type Network = (Ipv4Addr, Ipv4Addr);

pub(crate) fn allowed(src: SocketAddr, nets: &[Network]) -> bool {
    let SocketAddr::V4(a) = src else { return false };
    let ip = *a.ip();
    a.port() != 0
        && (ip.is_loopback()
            || (ip.is_private()
                && nets.iter().any(|&(local, mask)| {
                    let mask = u32::from(mask);
                    let host = u32::from(ip) & !mask;
                    mask != 0
                        && host != 0
                        && host != !mask
                        && u32::from(ip) & mask == u32::from(local) & mask
                })))
}

// LBL1 + 64 bit challenge + version + six reserved bytes. Same size response.
type Frame = [u8; 20];
pub(crate) fn query(bytes: &[u8]) -> Option<Frame> {
    let f: Frame = bytes.try_into().ok()?;
    (&f[..4] == b"LBL1" && f[12..14] != [0; 2] && f[14..] == [0; 6]).then_some(f)
}
pub(crate) fn reply(mut f: Frame, r: &RoomSummary) -> Frame {
    f[..4].copy_from_slice(b"LBR1");
    f[12..14].copy_from_slice(&PROTOCOL_VERSION.to_le_bytes());
    f[14..18].copy_from_slice(r.code.as_bytes());
    f[18] = r.humans;
    f[19] = r.max_humans | ((r.in_match as u8) << 7);
    f
}

#[cfg(feature = "client")]
pub use browser::*;

#[cfg(feature = "client")]
mod browser {
    use super::*;
    use crate::{
        authority,
        net::{client::NetClient, protocol::RoomConfig},
    };
    use std::{
        hash::{BuildHasher, RandomState},
        net::UdpSocket,
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };

    pub const PORT: u16 = 7778;

    fn broadcasts(nets: &[Network]) -> Vec<Ipv4Addr> {
        let mut out = Vec::new();
        for &(ip, mask) in nets {
            let dst = Ipv4Addr::from(ip.to_bits() | !mask.to_bits());
            if ip.is_private() && dst.is_private() && !out.contains(&dst) {
                out.push(dst);
                if out.len() == 8 {
                    break;
                }
            }
        }
        out
    }
    const INTERVAL: Duration = Duration::from_secs(2);
    const TIMEOUT: Duration = Duration::from_secs(6);

    #[derive(Clone)]
    pub struct Entry {
        pub addr: SocketAddr,
        pub code: String,
        pub humans: u8,
        pub capacity: u8,
        pub playing: bool,
        pub compatible: bool,
        seen: Instant,
    }
    impl Entry {
        pub fn issue(&self) -> Option<&'static str> {
            if !self.compatible {
                Some("版本不一致，请使用同一版游戏")
            } else if self.humans >= self.capacity {
                Some("房间已满")
            } else {
                None
            }
        }
    }
    struct Host {
        stop: mpsc::Sender<()>,
        thread: Option<thread::JoinHandle<()>>,
    }
    impl Drop for Host {
        fn drop(&mut self) {
            let _ = self.stop.send(());
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }
    struct Attempt {
        start: Instant,
        last: Instant,
        target: SocketAddr,
        code: Option<String>,
        skin: u8,
        spectate: bool,
    }
    pub struct Lan {
        #[cfg(test)]
        empty_lobby: bool,
        #[cfg(test)]
        ground_fixture: bool,
        nets: Vec<Network>,
        bind: Ipv4Addr,
        port: u16,
        socket: Option<UdpSocket>,
        frame: Frame,
        last_scan: Option<Instant>,
        attempt: Option<Attempt>,
        host: Option<Host>,
        pub nickname: String,
        pub config: RoomConfig,
        pub rooms: Vec<Entry>,
        pub message: String,
        pub input: String,
        pub page: usize,
        pub card: usize,
    }
    impl Lan {
        pub fn new() -> Self {
            let nets = if_addrs::get_if_addrs()
                .unwrap_or_default()
                .into_iter()
                .filter(|i| i.is_oper_up() && !i.is_p2p())
                .filter_map(|i| match i.addr {
                    if_addrs::IfAddr::V4(v)
                        if v.ip.is_private()
                            && (8..=30).contains(&v.netmask.to_bits().count_ones()) =>
                    {
                        Some((v.ip, v.netmask))
                    }
                    _ => None,
                })
                .collect();
            Self::init(Ipv4Addr::UNSPECIFIED, PORT, nets)
        }
        #[cfg(test)]
        pub(crate) fn loopback(port: u16) -> Self {
            Self::init(Ipv4Addr::LOCALHOST, port, vec![])
        }

        fn init(bind: Ipv4Addr, port: u16, nets: Vec<Network>) -> Self {
            Self {
                #[cfg(test)]
                empty_lobby: false,
                #[cfg(test)]
                ground_fixture: false,
                bind,
                port,
                nets,
                socket: None,
                frame: [0; 20],
                last_scan: None,
                attempt: None,
                host: None,
                nickname: String::new(),
                config: RoomConfig::default(),
                rooms: vec![],
                message: String::new(),
                input: String::new(),
                page: 0,
                card: 0,
            }
        }
        pub fn busy(&self) -> bool {
            self.attempt.is_some()
        }
        pub fn address(&self) -> String {
            if self.nets.is_empty() {
                return "未找到私有 IPv4，请检查网络".into();
            }
            let i = self.card % self.nets.len();
            format!(
                "{}:{}  #{}/{}",
                self.nets[i].0,
                self.port,
                i + 1,
                self.nets.len()
            )
        }
        fn probe(&mut self, direct: Option<SocketAddr>) -> Result<(), String> {
            let sock = match &self.socket {
                Some(s) => s,
                None => {
                    let s = UdpSocket::bind((self.bind, 0)).map_err(|_| "无法绑定发现端口")?;
                    s.set_nonblocking(true).map_err(|_| "无法初始化发现")?;
                    self.socket.insert(s)
                }
            };
            let mut f = [0; 20];
            f[..4].copy_from_slice(b"LBL1");
            f[4..12].copy_from_slice(&RandomState::new().hash_one(Instant::now()).to_le_bytes());
            f[12..14].copy_from_slice(&PROTOCOL_VERSION.to_le_bytes());
            self.frame = f;
            if let Some(addr) = direct {
                sock.send_to(&f, addr).map_err(|_| "无法发送，请检查地址")?;
            } else if self.bind.is_loopback() {
                sock.send_to(&f, (self.bind, self.port))
                    .map_err(|_| "回环失败")?;
            } else {
                sock.set_broadcast(true)
                    .map_err(|_| "广播不可用，请直接加入")?;
                let mut sent = false;
                for dst in broadcasts(&self.nets) {
                    sent |= sock.send_to(&f, (dst, self.port)).is_ok();
                }
                if !sent {
                    return Err("无可用广播，请检查私有网络或直接加入".into());
                }
            }
            Ok(())
        }
        pub fn scan(&mut self, manual: bool) {
            if self.busy()
                || self.last_scan.is_some_and(|t| {
                    t.elapsed()
                        < if manual {
                            Duration::from_secs(1)
                        } else {
                            INTERVAL
                        }
                })
            {
                return;
            }
            self.last_scan = Some(Instant::now());
            if let Err(e) = self.probe(None) {
                self.message = e
            } else if manual {
                self.message.clear()
            }
        }
        pub fn host(&mut self, skin: u8) -> Result<NetClient, String> {
            if self.nets.is_empty() && !self.bind.is_loopback() {
                return Err("未找到私有 IPv4，请连接路由器后重新进入".into());
            }
            let socket = UdpSocket::bind((self.bind, self.port))
                .map_err(|_| format!("UDP {} 端口被占用或无法绑定，请释放后重试", self.port))?;
            socket.set_nonblocking(true).map_err(|_| "无法启动房间")?;
            let target = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
            let mut c = NetClient::connect(&target.to_string())?;
            let (tx, stop) = mpsc::channel();
            let local = authority::Local {
                #[cfg(test)]
                empty_lobby: self.empty_lobby,
                owner: c.socket.local_addr().map_err(|_| "无法获取房主地址")?,
                stop,
                addresses: self.nets.clone(),
            };
            #[cfg(test)]
            let ground_fixture=self.ground_fixture;
            let thread = thread::Builder::new()
                .name("lan".into())
                .stack_size(32 << 20)
                .spawn(move || {
                    #[cfg(test)]
                    crate::editor::combat::survival::TEST_GROUND_START.set(ground_fixture);
                    authority::serve(socket, Some(local))
                })
                .map_err(|_| "无法启动房间线程")?;
            self.host = Some(Host {
                stop: tx,
                thread: Some(thread),
            });
            self.begin(target, None, skin, false);
            self.socket = None;
            c.create_room(if self.nickname.is_empty(){"Host".into()}else{self.nickname.clone()}, skin, self.config);
            Ok(c)
        }
        fn begin(&mut self, target: SocketAddr, code: Option<String>, skin: u8, spectate: bool) {
            let start = Instant::now();
            self.message.clear();
            self.attempt = Some(Attempt {
                start,
                last: start,
                target,
                code,
                skin,
                spectate,
            });
        }
        pub fn direct(&mut self, skin: u8) -> Result<(), String> {
            let s = self.input.trim();
            let addr = s
                .parse::<SocketAddr>()
                .or_else(|_| s.parse::<Ipv4Addr>().map(|ip| (ip, self.port).into()))
                .map_err(|_| "请输入房主 IPv4 或 IPv4:端口")?;
            if !allowed(addr, &self.nets) {
                return Err("请使用同网段的私有 IPv4 和有效端口".into());
            }
            self.probe(Some(addr))?;
            self.begin(addr, None, skin, false);
            Ok(())
        }
        pub fn join(&mut self, r: &Entry, skin: u8) -> Result<NetClient, String> {
            if let Some(e) = r.issue() {
                return Err(e.into());
            }
            let mut c = NetClient::connect(&r.addr.to_string())?;
            self.begin(r.addr, Some(r.code.clone()), skin, r.playing);
            self.socket = None;
            c.join_as(r.code.clone(), if self.nickname.is_empty(){"Guest".into()}else{self.nickname.clone()}, skin, r.playing);
            Ok(c)
        }
        fn parse(&self, bytes: &[u8], addr: SocketAddr) -> Option<Entry> {
            if bytes.len() != 20
                || &bytes[..4] != b"LBR1"
                || self.frame[..4] != *b"LBL1"
                || bytes[4..12] != self.frame[4..12]
                || !allowed(addr, &self.nets)
                || self
                    .attempt
                    .as_ref()
                    .map_or(addr.port() != self.port, |a| addr != a.target)
                || !bytes[14..18]
                    .iter()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            {
                return None;
            }
            let capacity = bytes[19] & 127;
            if bytes[18] == 0
                || bytes[18] > capacity
                || capacity > crate::net::protocol::MAX_HUMAN_PLAYERS_PER_ROOM as u8
            {
                return None;
            }
            Some(Entry {
                addr,
                code: String::from_utf8(bytes[14..18].into()).ok()?,
                humans: bytes[18],
                capacity,
                playing: bytes[19] & 128 != 0,
                compatible: bytes[12..14] == PROTOCOL_VERSION.to_le_bytes(),
                seen: Instant::now(),
            })
        }
        pub fn cancel(&mut self, c: &mut Option<NetClient>, reason: &str) {
            if let Some(mut c) = c.take() {
                c.leave_room()
            }
            self.host = None;
            self.socket = None;
            self.attempt = None;
            self.rooms.clear();
            self.message = reason.into();
        }
        // Called immediately after NetClient::poll, including during a match.
        pub fn update(&mut self, c: &mut Option<NetClient>) -> Result<(), String> {
            if self
                .host
                .as_ref()
                .and_then(|h| h.thread.as_ref())
                .is_some_and(|t| t.is_finished())
            {
                return Err("房间服务已停止，请重新创建".into());
            }
            if let Some(client) = c {
                if client.last_error.as_deref() == Some(CLOSED) {
                    return Err(CLOSED.into());
                }
                if client.lobby.is_some() {
                    self.attempt = None;
                    if !client.connected {
                        return Err("房主连接中断，请重新加入".into());
                    }
                    return Ok(());
                }
                if let Some(err) = client.last_error.take() {
                    return Err(err);
                }
            }
            self.rooms.retain(|r| r.seen.elapsed() < TIMEOUT);
            if self.attempt.is_none() {
                self.scan(false)
            }
            let mut buf = [0; 21];
            for _ in 0..32 {
                let Some((n, src)) = self
                    .socket
                    .as_ref()
                    .and_then(|s| s.recv_from(&mut buf).ok())
                else {
                    break;
                };
                let Some(r) = self.parse(&buf[..n], src) else {
                    continue;
                };
                if let Some(a) = &self.attempt {
                    *c = Some(self.join(&r, a.skin)?);
                    return Ok(());
                }
                if let Some(old) = self.rooms.iter_mut().find(|o| o.addr == src) {
                    *old = r
                } else if self.rooms.len() < 64 {
                    self.rooms.push(r)
                }
            }
            if let Some(a) = &mut self.attempt {
                if a.start.elapsed() > TIMEOUT {
                    return Err("连接超时，请检查地址、版本和防火墙".into());
                }
                if a.last.elapsed() > Duration::from_millis(600) {
                    a.last = Instant::now();
                    if let Some(c) = c {
                        if let Some(code) = &a.code {
                            c.join_as(
                                code.clone(),
                                if self.nickname.is_empty() { "Guest".into() } else { self.nickname.clone() },
                                a.skin,
                                a.spectate,
                            )
                        } else {
                            c.create_room(if self.nickname.is_empty() { "Host".into() } else { self.nickname.clone() }, a.skin, self.config)
                        }
                    } else {
                        let addr = a.target;
                        self.probe(Some(addr))?
                    }
                }
            }
            Ok(())
        }
    }

    #[cfg(test)]
    pub(crate) mod tests {
        use super::*;
        use crate::net::protocol::NetPrepAction;

        fn wait(mut condition: impl FnMut() -> bool) {
            let start = Instant::now();
            while !condition() {
                assert!(start.elapsed() < Duration::from_secs(5), "LAN timeout");
                thread::sleep(Duration::from_millis(5));
            }
        }
        fn local(port: u16) -> Lan {
            Lan::init(Ipv4Addr::LOCALHOST, port, vec![])
        }
        #[test]
        fn v23_lan_full_roster(){
            use crate::editor::{combat::guards,delta};
            use crate::net::protocol::*;
            let port=unused();
            let mut server=local(port);
            server.empty_lobby=true;
            server.ground_fixture=true;
            let mut p=crate::profile::Profile::legacy();
            p.guards=guards::defaults(&delta::map().board,71);
            for i in 0..20-guards::total(&p.guards){
                p.guards[i].members.push(Default::default());
                p.guards[i].count+=1;
            }
            p.guards[0].name="松塔".into();
            let crc=p.crc();
            let scope=crate::profile::enter(Some(std::sync::Arc::new(p)));
            let mut host=Some(server.host(0).unwrap());
            drop(scope);
            wait(||{pump(&mut server,&mut host);!server.busy()});
            let mut cs=vec![host.unwrap()];
            let code=cs[0].lobby.as_ref().unwrap().code.clone();
            cs[0].send(&ClientPacket::HostTeam{slot:0,team:3});
            wait(||{cs[0].poll();cs[0].lobby.as_ref().unwrap().slots[0].team==3});
            cs[0].host_set_config(RoomConfig{survival:true,..Default::default()});
            wait(||{cs[0].poll();cs[0].lobby.as_ref().unwrap().config.survival});
            for j in 1..16{
                let mut c=NetClient::connect(&format!("127.0.0.1:{port}")).unwrap();
                c.join_room(code.clone(),format!("Human{j}"),1);
                wait(||{for peer in &mut cs{peer.poll();}c.poll();c.lobby.is_some()});
                c.update_player(1,None,true);
                cs.push(c);
            }
            wait(||{for c in &mut cs{c.poll();}
                cs.iter().all(|c|c.lobby.as_ref().is_some_and(|l|l.slots.len()==16&&l.slots.iter().all(|s|s.is_human&&s.ready))&&c.download.profile.as_ref().is_some_and(|p|p.crc()==crc))
            });
            cs[0].host_start_match();
            wait(||{for c in &mut cs{c.poll();}cs.iter().all(|c|c.latest_snapshot.is_some())});
            for (j,c) in cs.iter().enumerate(){
                let s=c.latest_snapshot.as_ref().unwrap();
                assert_eq!(s.guard_plan.is_some(),j==0);
                c.send(&ClientPacket::Deploy{match_id:s.match_id,seq:1,point:j as u8,ready:true});
            }
            wait(||{for c in &mut cs{c.poll();}cs[0].latest_snapshot.as_ref().is_some_and(|s|s.alive_count==16&&s.guard_positions.len()==20)});
            assert!(cs[1..].iter().all(|c|c.latest_snapshot.as_ref().unwrap().guard_positions.is_empty()));
            println!("LAN v23 16 humans + 20 guards, profile {crc:08X}, host-only live debug");
            cs[0].host_return_lobby();wait(||{for c in &mut cs{c.poll();}cs.iter().all(|c|c.pending_return_lobby)});
            cs[0].host_remove_slot(15);
            wait(||{for c in &mut cs{c.poll();}cs[15].lobby.is_none()&&cs[0].lobby.as_ref().unwrap().slots.len()==15});
            for c in cs.iter_mut().rev(){c.leave_room();}
        }
        #[test]
        fn loot_cache_loopback() {
            use crate::{
                editor::{board::*, delta},
                game::VicinityRef,
                inventory_action::{InventoryAction, PendingOrigin},
                net::protocol::*,
                sim_math::*,
            };
            let port = std::env::var("GRASS_DEDICATED_PORT")
                .ok()
                .map(|s| s.parse().unwrap());
            let port_num = port.unwrap_or_else(unused);
            let mut lan = local(port_num);
            lan.empty_lobby = true;
            lan.ground_fixture=true;
            let config = RoomConfig {
                survival: true,
                ..Default::default()
            };
            let mut profile = crate::profile::Profile::legacy();
            profile.guards.clear();
            let _scope = crate::profile::enter(Some(std::sync::Arc::new(profile)));
            let mut host = if let Some(port) = port {
                let mut h = NetClient::connect(&format!("127.0.0.1:{port}")).unwrap();
                h.create_room("Host".into(), 0, config);
                wait(|| {
                    h.poll();
                    h.lobby.is_some()
                });
                h
            } else {
                let mut h = Some(lan.host(0).unwrap());
                wait(|| {
                    pump(&mut lan, &mut h);
                    !lan.busy()
                });
                h.unwrap()
            };
            host.host_set_config(config);
            wait(|| {
                host.poll();
                host.lobby.as_ref().unwrap().config.survival
            });
            let code = host.lobby.as_ref().unwrap().code.clone();
            let mut cs = vec![host];
            for i in 1..4 {
                let mut c = NetClient::connect(&format!("127.0.0.1:{port_num}")).unwrap();
                c.join_as(code.clone(), format!("Seat{i}"), 1, i == 3);
                wait(|| {
                    for c in &mut cs {
                        c.poll();
                    }
                    c.poll();
                    c.lobby.is_some()
                });
                cs.push(c);
            }
            for (i, c) in cs[..3].iter().enumerate() {
                c.update_player(0, Some(i as u8), true);
            }
            wait(|| {
                for c in &mut cs {
                    c.poll();
                }
                cs[0]
                    .lobby
                    .as_ref()
                    .unwrap()
                    .slots
                    .iter()
                    .all(|s| s.ready || s.spectator)
            });
            cs[0].host_start_match();
            wait(|| {
                for c in &mut cs {
                    c.poll();
                }
                cs.iter().all(|c| c.latest_snapshot.is_some())
            });
            let snap = |c: &NetClient| c.latest_snapshot.clone().unwrap();
            let mid = snap(&cs[0]).match_id;
            let sites = &cs[0].pending_match_start.as_ref().unwrap().spawn_points;
            let board = &delta::map().board;
            let point = sites
                .iter()
                .position(|&(x, y)| {
                    delta::map().homes.iter().any(|&(a, b, w, h)| {
                        (a + 1..a + w - 1).contains(&(x as i32)) && (b + 1..b + h - 1).contains(&(y as i32))
                    })
                })
                .unwrap();
            for c in &cs[..3] {
                c.send(&ClientPacket::Deploy {
                    match_id: mid,
                    seq: 1,
                    point: point as u8,
                    ready: true,
                });
            }
            wait(|| {
                for c in &mut cs {
                    c.poll();
                }
                cs[..3].iter().all(|c| snap(c).prep_timer <= 0.)
            });
            let pos = |c: &NetClient| {
                let s = snap(c);
                let f = s.fighters.iter().find(|f| f.slot == s.local_slot).unwrap();
                vec2(f.x, f.y)
            };
            let from = pos(&cs[0]);
            let med = snap(&cs[0])
                .drops
                .into_iter()
                .filter(|d| d.kind_tag == 6)
                .min_by_key(|d| from.distance_squared(vec2(d.x, d.y)) as i32)
                .unwrap();
            let goal = vec2(med.x, med.y);
            println!(
                "spawn={:?} goal={goal:?}",
                cs[..3].iter().map(pos).collect::<Vec<_>>()
            );
            let walk = |cs: &mut Vec<NetClient>, i: usize, goal: Vec2| {
                let dist = board.distances(cell(goal));
                let mut t = cell(pos(&cs[i]));
                while t != cell(goal) {
                    t = [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y]
                        .map(|d| t + d)
                        .into_iter()
                        .find(|&p| dist[index(p)] < dist[index(t)])
                        .unwrap();
                    wait(|| {
                        for c in &mut *cs {
                            c.poll();
                        }
                        let d = center(t) - pos(&cs[i]);
                        let a = d.clamp_length_max(12.) / 12.;
                        cs[i].send_input(NetInput {
                            move_x: (a.x * 100.) as i8,
                            move_y: (a.y * 100.) as i8,
                            aim_x: 1.,
                            ..Default::default()
                        });
                        d.length() < 4.
                    });
                }
                cs[i].send_input(NetInput {
                    aim_x: 1.,
                    ..Default::default()
                });
            };
            let take = |id| ClientPacket::InventoryAction {
                match_id: mid,
                seq: 1,
                action: InventoryAction::Quick(PendingOrigin::Vicinity(VicinityRef::SkirmishDrop(id))),
            };
            walk(&mut cs, 2, goal);
            cs[2].send(&take(med.id));
            wait(|| {
                for c in &mut cs {
                    c.poll();
                }
                !snap(&cs[2]).inventory.items.is_empty()
            });
            walk(&mut cs, 2, from);
            cs.remove(2).leave_room();
            cs[2].send(&ClientPacket::Observe {
                match_id: mid,
                seq: 1,
                target: Some(0),
            });
            walk(&mut cs, 1, from);
            println!(
                "looters {:?} {:?}, spectator {:?}",
                pos(&cs[0]),
                pos(&cs[1]),
                snap(&cs[2]).observing
            );
            let cache = |c: &NetClient| snap(c).drops.into_iter().find(|d| d.cache.is_some());
            println!(
                "cache tags {:?}",
                cs.iter()
                    .map(|c| cache(c).map(|d| d.kind_tag))
                    .collect::<Vec<_>>()
            );
            wait(|| {
                for c in &mut cs {
                    c.poll();
                }
                cs[..2]
                    .iter()
                    .all(|c| cache(c).is_some_and(|d| d.kind_tag == 6))
                    && cache(&cs[2]).is_some_and(|d| d.kind_tag == 8)
            });
            let id = cache(&cs[0]).unwrap().id;
            assert_eq!(cache(&cs[1]).unwrap().id, id);
            for i in [2, 0, 1, 1, 0] {
                cs[i].send(&take(id));
            }
            wait(|| {
                for c in &mut cs {
                    c.poll();
                }
                cs[..2].iter().all(|c| snap(c).inventory_ack == 1) && cs.iter().all(|c| cache(c).is_none())
            });
            assert_eq!(snap(&cs[2]).inventory_ack, 0);
            let got: Vec<_> = cs.iter().map(|c| snap(c).inventory.items).collect();
            assert_eq!(got.iter().flatten().count(), 1);
            assert_eq!(
                got.iter().flatten().next().unwrap().kind.to_drop_item(),
                med.to_item()
            );
            println!(
                "v25 death cache item {id}, duplicate sends, owner inventories {got:?}, spectator marker only, all lists cleared"
            );
            for c in cs.iter_mut().rev() {
                c.leave_room();
            }
        }

        #[test]
        fn grass_loopback() {
            use crate::editor::{board::*, delta};
            use crate::net::protocol::*;
            use crate::sim_math::*;
            let external = std::env::var("GRASS_DEDICATED_PORT")
                .ok()
                .map(|s| s.parse::<u16>().unwrap());
            let port = external.unwrap_or_else(unused);
            let mut server = local(port);
            server.empty_lobby = true;
            server.ground_fixture=true;
            let connect = || NetClient::connect(&format!("127.0.0.1:{port}")).unwrap();
            let config = RoomConfig {
                survival: true,
                ..Default::default()
            };
            let plan=crate::editor::combat::guards::Post {name:String::new(),zone:false,spread:false,members:vec![Default::default();2],points:vec![[38,12],[45,12],[43,17]],radius:10,cycle:true,count:2};
            let mut profile=crate::profile::Profile::legacy();
            profile.guards=vec![plan.clone()];
            let _scope=crate::profile::enter(Some(std::sync::Arc::new(profile)));
            let mut host = if external.is_some() {
                let mut h = connect();
                h.create_room("Host".into(), 0, config);
                wait(|| {
                    h.poll();
                    h.lobby.is_some()
                });
                h
            } else {
                let mut h = Some(server.host(0).unwrap());
                wait(|| {
                    pump(&mut server, &mut h);
                    !server.busy()
                });
                let mut h = h.unwrap();
                h.host_set_config(config);
                wait(|| {
                    h.poll();
                    h.lobby.as_ref().unwrap().config.survival
                });
                h
            };
            let code = host.lobby.as_ref().unwrap().code.clone();
            let mut guest = connect();
            guest.join_room(code.clone(), "Guest".into(), 1);
            wait(|| {
                host.poll();
                guest.poll();
                guest.lobby.is_some()
            });
            host.update_player(0, Some(0), true);
            guest.update_player(1, Some(1), true);
            wait(|| {
                host.poll();
                guest.poll();
                let l = host.lobby.as_ref().unwrap();
                l.slots.len() == 2 && l.slots.iter().all(|s| s.ready && s.is_human)
            });
            host.host_start_match();
            wait(|| {
                host.poll();
                guest.poll();
                host.pending_match_start.is_some() && guest.pending_match_start.is_some()
            });
            let init = host.pending_match_start.as_ref().unwrap().clone();
            let match_id = init.match_id;
            wait(||{host.poll();guest.poll();host.latest_snapshot.as_ref().is_some_and(|s|s.guard_plan.as_ref().is_some_and(|(_,p)|p==&[plan.clone()]))&&guest.latest_snapshot.is_some()});
            assert!(guest.latest_snapshot.as_ref().unwrap().guard_plan.is_none());
            let board = &delta::map().board;
            // Find the shortest unobstructed walk from a shared deployment
            // to cover within the other seat's line of sight.
            let mut routes = Vec::new();
            for (k, &(x, y)) in init.spawn_points.iter().enumerate() {
                let p = ivec2(x as i32, y as i32);
                let q = (0i32..=16)
                    .flat_map(|d| {
                        (-d..=d)
                            .flat_map(move |x| [-(d - x.abs()), d - x.abs()].map(move |y| p + ivec2(x, y)))
                    })
                    .find(|&v| {
                        board.in_bounds(v)
                            && !board.blocked(center(v), 10.)
                            && !board.water(center(v))
                            && (v - p).length_squared() >= 16
                    })
                    .unwrap();
                for (id, start, other) in [(0, p, q), (1, q, p)] {
                    for y in -7..=7 {
                        for x in -7..=7 {
                            let t = start + ivec2(x, y);
                            if !delta::cover(delta::N, t)
                                || (other - t).length_squared() > 100
                                || (other - t).length_squared() < 2
                            {
                                continue;
                            }
                            if [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y].into_iter().all(|a| {
                                crate::editor::fog::has_line_of_sight(
                                    board,
                                    center(other),
                                    center(t) + a * 7.,
                                    false,
                                )
                            }) && (0..=64)
                                .all(|n| !board.blocked(center(start).lerp(center(t), n as f32 / 64.), 11.))
                            {
                                routes.push(((start - t).length_squared(), k, id, t));
                            }
                        }
                    }
                }
            }
            let (_, k, id, t) = routes
                .into_iter()
                .filter(|r|r.2==0 && r.3.y==125 && (164..=165).contains(&r.3.x))
                .min_by_key(|r| r.0)
                .expect("open approach");
            println!(
                "dedicated={external:?} seed={} point={k} seat={id} cover={t:?}",
                init.seed
            );
            let mut cs = if id == 0 {
                [host, guest]
            } else {
                [guest, host]
            };
            for c in &cs {
                c.send(&ClientPacket::Deploy {
                    match_id,
                    seq: 1,
                    point: k as u8,
                    ready: true,
                });
            }
            let snap = |c: &NetClient| c.latest_snapshot.clone().unwrap();
            let target = |c: &NetClient| snap(c).fighters.into_iter().find(|f| f.slot == id);
            wait(|| {
                for c in &mut cs {
                    c.poll();
                }
                cs.iter().all(|c| {
                    c.latest_snapshot
                        .as_ref()
                        .is_some_and(|s| s.alive_count == 2)
                })
            });
            wait(|| {
                for c in &mut cs {
                    c.poll();
                }
                let f = target(&cs[0]).unwrap();
                let d = center(t) - vec2(f.x, f.y);
                let a = d.clamp_length_max(14.) / 14.;
                cs[0].send_input(NetInput {
                    aim_x: 1.,
                    move_x: (100. * a.x) as i8,
                    move_y: (100. * a.y) as i8,
                    ..Default::default()
                });
                d.length() < 4.
            });
            cs[0].send_input(NetInput {
                aim_x: 1.,
                ..Default::default()
            });
            let hidden = |c: &NetClient| target(c).is_some_and(|f| f.flags & F_CONCEALED != 0);
            wait(|| {
                for c in &mut cs {
                    c.poll();
                }
                hidden(&cs[0]) && target(&cs[1]).is_none()
            });
            assert_eq!(snap(&cs[0]).guard_positions.len(),2);
            assert!(snap(&cs[1]).guard_positions.is_empty());
            let mut watch = connect();
            watch.join_as(code, "Watch".into(), 2, true);
            wait(|| {
                for c in &mut cs {
                    c.poll();
                }
                watch.poll();
                watch.latest_snapshot.is_some() && hidden(&watch)
            });
            assert!(snap(&watch).guard_positions.is_empty() && snap(&watch).guard_plan.is_none());
            watch.send(&ClientPacket::Observe {
                match_id,
                seq: 1,
                target: Some(1 - id),
            });
            wait(|| {
                watch.poll();
                snap(&watch).observing == Some(1 - id) && hidden(&watch)
            });
            println!(
                "before turn {:?}",
                snap(&watch)
                    .fighters
                    .iter()
                    .map(|f| (f.slot, f.x, f.y, f.flags))
                    .collect::<Vec<_>>()
            );

            cs[0].send_input(NetInput {
                aim_x: -1.,
                ..Default::default()
            });
            let turned = snap(&cs[0]).tick;
            wait(|| {for c in &mut cs {c.poll();} watch.poll();snap(&cs[0]).tick>turned+10});
            assert!(hidden(&cs[0]) && target(&cs[1]).is_none() && hidden(&watch));
            cs[0].send_input(NetInput { aim_x:-1.,move_x:100,..Default::default() });
            wait(|| {
                for c in &mut cs {
                    c.poll();
                }
                watch.poll();
                !hidden(&cs[0]) && target(&cs[1]).is_some() && !hidden(&watch)
            });
            let tick = snap(&cs[0]).tick;
            cs[0].send_input(NetInput{aim_x:-1.,..Default::default()});
            wait(|| {
                for c in &mut cs {
                    c.poll();
                }
                watch.poll();
                hidden(&cs[0]) && target(&cs[1]).is_none() && hidden(&watch)
            });
            let elapsed = snap(&cs[0]).tick - tick;
            println!(
                "v{PROTOCOL_VERSION} late spectator + follow, reveal tick {tick}, hidden again after {elapsed} ticks"
            );
            assert!((116..=126).contains(&elapsed));
            let mut crossed_shallow = false;
            let shore_tick = snap(&cs[0]).tick;
            wait(||{
                for c in &mut cs {c.poll();}
                let f=target(&cs[0]).unwrap();
                // First column with deep water two rows north. The full
                // eastward route is covered by shore_walk_preserves_full_east_route.
                let here = vec2(f.x, f.y);
                crossed_shallow |= board.water(here) && !board.deep(here);
                let north=f.x>=center(ivec2(174,125)).x;
                for c in &mut cs {c.send_input(NetInput{move_x:if north{0}else{100},move_y:if north{-100}else{0},aim_x:1.,flags:INPUT_RUN,..Default::default()});}
                board.deep(vec2(f.x,f.y))
            });
            assert!(crossed_shallow);
            let travel = snap(&cs[0]).tick - shore_tick;
            assert!(travel <= 5 * 60, "crossing took {travel} ticks");
            println!("water reached via shallow bank in {travel} ticks");
            cs[1].send_input(NetInput{aim_x:1.,..Default::default()});
            wait(||{
                for c in &mut cs {c.poll();}
                cs[0].send_input(NetInput{aim_x:1.,flags:INPUT_DIVE|INPUT_HELD|INPUT_JUMP,..Default::default()});
                let f=target(&cs[0]).unwrap();
                f.diving && f.oxygen<0.95 && f.lift==0. && f.held.is_none() && target(&cs[1]).is_none()
            });
            println!("hidden");
            let low=target(&cs[0]).unwrap().oxygen;
            wait(||{
                for c in &mut cs {c.poll();}
                cs[0].send_input(NetInput{aim_x:1.,..Default::default()});
                target(&cs[0]).unwrap().oxygen>low && target(&cs[1]).is_some_and(|f|!f.diving)
            });
            println!("deep water enemy omitted and restored, oxygen={low}");
            let start = Instant::now();
            loop {
                for c in &mut cs { c.poll(); }
                watch.poll();
                cs[0].send_input(NetInput{aim_x:1.,flags:INPUT_DIVE,..Default::default()});
                let current = snap(&cs[0]);
                if cs.iter().all(|c| snap(c).match_ended) {break;}
                assert!(start.elapsed()<Duration::from_secs(23), "drowning timeout");
                if target(&cs[0]).is_some_and(|f|f.diving && f.hp>0.) && !current.match_ended
                    && snap(&cs[1]).tick>=current.tick && start.elapsed()>Duration::from_secs(1)
                    && !snap(&cs[1]).match_ended {
                    assert!(target(&cs[1]).is_none());
                }
                thread::sleep(Duration::from_millis(7));
            }
            for c in &cs {
                let s=snap(c);
                let victim=s.stats.iter().find(|st|st.slot==id).unwrap();
                assert_eq!(victim.deaths,1);
                assert_eq!(victim.environment.map(|(tag,_)|kill_cause_from_u8(tag,0)),Some(crate::editor::combat::KillCause::Drowning));
                assert!(s.stats.iter().all(|st|st.eliminations==0));
                assert_eq!(s.alive_count,1);
                assert_eq!(s.winner_team,Some(1));
                assert_eq!(c.new_events.iter().filter(|ev|matches!(ev.kind, NetEventKind::Kill{killer:255,victim,cause_tag:5,..} if victim==id)).count(),1);
                println!("v{PROTOCOL_VERSION} viewer={} drowning: one environmental death, no killer, winner={:?}",s.local_slot,s.winner_team);
            }
            cs[0].host_return_lobby();
            wait(||{
                for c in &mut cs{c.poll();}
                watch.poll();
                cs.iter().all(|c|c.pending_return_lobby) && watch.pending_return_lobby
            });
            cs[1].update_player(1,Some(1),true);
            wait(||{
                for c in &mut cs{c.poll();}
                cs[0].lobby.as_ref().unwrap().slots.iter().all(|s|s.ready || s.spectator)
            });
            cs[0].host_start_match();
            wait(||{
                for c in &mut cs{c.poll();}watch.poll();
                cs.iter().all(|c|c.latest_snapshot.as_ref().is_some_and(|s|s.match_id!=match_id && s.prep_timer>0.))
            });
            for c in &cs {
                let s=snap(c);
                assert!(s.inventory.items.is_empty() && s.inventory.treatment==Default::default());
                assert!(s.waypoints.is_empty() && s.guard_positions.is_empty());
            }
            assert_eq!(snap(&cs[0]).guard_plan.unwrap().0,0);
            println!("rematch cleared plan, inventory, effects and marks");
            use crate::inventory_action::{InventoryAction as Action,PendingOrigin as Origin};
            let new_id=snap(&cs[0]).match_id;
            // Low-tier cottages may legitimately have no medicine. Use a
            // server-advertised rich house for the inventory round trip.
            let restart=cs[0].pending_match_start.as_ref().unwrap();
            let sites=&restart.spawn_points;
            let rich=restart.survival_geometry.unwrap();
            let point=sites.iter().position(|&(x,y)|{
                let p=ivec2(x as i32,y as i32);
                rich[..2].contains(&center(p).to_array()) &&
                    delta::map().homes.iter().any(|&(a,b,w,h)|
                        (a+1..a+w-1).contains(&p.x) && (b+1..b+h-1).contains(&p.y))
            }).unwrap();
            for (j,c) in cs.iter().enumerate(){
                c.send(&ClientPacket::Deploy{match_id:new_id,seq:1,point:((point+j)%sites.len()) as u8,ready:true});
            }
            wait(||{for c in &mut cs {c.poll();}snap(&cs[0]).prep_timer<=0.});
            let me=target(&cs[0]).unwrap();
            let from=vec2(me.x,me.y);
            let med=snap(&cs[0]).drops.into_iter().filter(|d|d.kind_tag==6)
                .min_by_key(|d|from.distance_squared(vec2(d.x,d.y)) as i32).unwrap();
            let goal=vec2(med.x,med.y);
            let dist=board.distances(cell(goal));
            let mut tile=cell(from);
            while tile!=cell(goal) {
                tile=[IVec2::X,-IVec2::X,IVec2::Y,-IVec2::Y].map(|d|tile+d).into_iter().find(|&p|dist[index(p)]<dist[index(tile)]).unwrap();
                wait(||{
                    for c in &mut cs {c.poll();}
                    let f=target(&cs[0]).unwrap();
                    let delta=center(tile)-vec2(f.x,f.y);
                    let axis=delta.clamp_length_max(12.)/12.;
                    cs[0].send_input(NetInput{move_x:(axis.x*100.)as i8,move_y:(axis.y*100.)as i8,aim_x:1.,..Default::default()});
                    delta.length()<4.
                });
            }
            cs[0].send_input(NetInput{aim_x:1.,..Default::default()});
            let mut command=|seq,action|{
                let p=ClientPacket::InventoryAction{match_id:new_id,seq,action};
                cs[0].send(&p);cs[0].send(&p);
                wait(||{for c in &mut cs {c.poll();}snap(&cs[0]).inventory_ack>=seq});
                snap(&cs[0])
            };
            let picked=command(1,Action::Quick(Origin::Vicinity(crate::game::VicinityRef::SkirmishDrop(med.id))));
            assert_eq!(picked.inventory.items.len(),1);
            let item=picked.inventory.items[0];
            assert_eq!(item.kind.to_drop_item(),med.to_item());
            let full=command(2,Action::Quick(Origin::BagItem(item.id)));
            // A drink starts boosting even at full HP. A second distinct command
            // cancels it, while duplicate packets must never toggle it twice.
            use crate::inventory::Medicine::Drink;
            let (full, drop_seq) = if matches!(med.to_item(), crate::editor::combat::DropItem::Med(Drink, _)) {
                let mut expected = picked.inventory.clone();
                assert!(expected.start_med_for(item.id, Drink, 100., 100.));
                let (id, kind, left, total) = full.inventory.treatment.using.unwrap();
                assert!(left > 0 && left <= total);
                assert_eq!(Some((id, kind, total, total)), expected.treatment.using);
                expected.treatment.using = Some((id, kind, left, total));
                assert_eq!(full.inventory, expected);
                (command(3, Action::Quick(Origin::BagItem(item.id))), 4)
            } else {
                (full, 3)
            };
            assert_eq!(full.inventory,picked.inventory);
            let dropped=command(drop_seq,Action::Drag(Origin::BagItem(item.id),[40.,40.]));
            assert!(dropped.inventory.items.is_empty());
            assert!(dropped.drops.iter().any(|d|d.to_item()==med.to_item()));
            println!("round two medicine {:?} pickup/full HP/drop with duplicate packets",med.to_item());
            for c in &mut cs {
                c.leave_room();
            }
            watch.leave_room();
        }

        fn unused() -> u16 {
            UdpSocket::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port()
        }
        fn pump(lan: &mut Lan, c: &mut Option<NetClient>) {
            if let Some(c) = c {
                c.poll()
            }
            lan.update(c).unwrap()
        }
        pub(crate) fn workshop_room(source: &str, profile: crate::profile::Profile) {
            use crate::profile::{Profile, current, enter};
            use std::sync::Arc;
            let port = unused();
            let mut server = local(port);
            server.empty_lobby = true;
            let mut member = local(port);
            let crc = profile.crc();
            let local = Profile::factory();
            let original = local.crc();
            assert_ne!(original, crc);
            let _local = enter(Some(Arc::new(local)));
            let mut host = {
                let _upload = enter(Some(Arc::new(profile.clone())));
                Some(server.host(1).unwrap())
            };
            wait(|| {
                pump(&mut server, &mut host);
                !server.busy() && host.as_ref().is_some_and(|c| c.lobby.is_some())
            });
            let mut guest = None;
            member.input = format!("127.0.0.1:{port}");
            member.direct(2).unwrap();
            wait(|| {
                pump(&mut server, &mut host);
                pump(&mut member, &mut guest);
                guest.as_ref().is_some_and(|c| c.download.profile.is_some())
            });
            for c in [host.as_ref().unwrap(), guest.as_ref().unwrap()] {
                assert_eq!(c.lobby.as_ref().unwrap().profile_crc,crc);
                assert!(c.lobby.as_ref().unwrap().slots.iter().all(|s| s.is_human));
            }
            {
                let _in_room = enter(guest.as_ref().unwrap().download.profile.clone());
                assert_eq!(current(Profile::bytes).unwrap(), profile.bytes());
                assert_eq!(current(Profile::crc),Some(crc));
                assert_eq!(crate::editor::combat::max_hp(),profile.combat.max_hp);
                member.cancel(&mut guest, "");
            }
            assert!(guest.is_none());
            assert_eq!(current(Profile::crc),Some(original));
            server.cancel(&mut host, "");
            println!("room {source} host/server/member={crc:08X} restored={original:08X}");
        }
        #[test]
        fn gun_lab_loopback() {
            let port = unused();
            let mut server = local(port);
            server.empty_lobby = true;
            let mut browser = local(port);
            let mut custom = crate::profile::Profile::legacy();
            use crate::gun_settings::Field;
            custom.tuning.crossbow.set(Field::Zoom, 2.75);
            custom.tuning.carbine.set(Field::Push, 17.);
            use crate::attachments::AttachmentKind;
            let local_stock = AttachmentKind::LightStock.tuning();
            custom.attachments.0[AttachmentKind::LightStock.index()].0[22] = -0.325;
            custom.combat.max_hp = 171.;
            custom.combat.frost_starting_ammo = 11.;
            let scope = crate::profile::enter(Some(std::sync::Arc::new(custom)));
            let mut h = Some(server.host(1).unwrap());
            drop(scope);
            wait(|| {
                pump(&mut server, &mut h);
                !server.busy()
            });
            let mut g = None;
            browser.input = format!("127.0.0.1:{port}");
            browser.direct(2).unwrap();
            wait(|| {
                pump(&mut browser, &mut g);
                g.as_ref().is_some_and(|c| c.download.profile.is_some())
            });
            let local_hp = crate::editor::combat::max_hp();
            {
                let _scope = crate::profile::enter(g.as_ref().unwrap().download.profile.clone());
                let remote = crate::profile::current(|p| p.tuning).unwrap();
                assert_eq!(crate::editor::combat::max_hp(), 171.);
                assert_eq!(AttachmentKind::LightStock.tuning().0[22], -0.325);
                assert_eq!(remote.crossbow[Field::Zoom], 2.75);
                assert_eq!(remote.carbine[Field::Push], 17.);
            }
            let host = h.as_mut().unwrap();
            let guest = g.as_mut().unwrap();
            assert!(guest.lobby.as_ref().unwrap().slots.iter().all(|s| s.is_human));
            guest.update_player(2, Some(1), true);
            host.update_player(1, Some(0), true);
            wait(|| {
                host.poll();
                guest.poll();
                host.lobby
                    .as_ref()
                    .unwrap()
                    .slots
                    .iter()
                    .all(|s| s.is_human && s.ready)
            });
            host.host_start_match();
            wait(|| {
                host.poll();
                guest.poll();
                host.pending_match_start.is_some() && guest.pending_match_start.is_some()
            });
            let a=host.pending_match_start.take().unwrap();
            let b=guest.pending_match_start.take().unwrap();
            assert_ne!(a.local_slot,b.local_slot);
            for c in [&*host, &*guest] {
                c.send_prep_action(NetPrepAction::RequestDeploy);
            }
            wait(|| {
                host.poll();
                guest.poll();
                [&*host, &*guest].iter().all(|c| {
                    c.latest_snapshot.as_ref().is_some_and(|s| {
                        s.tick > 2 && s.fighters.iter().any(|f| f.slot == s.local_slot && f.hp > 0.)
                    })
                })
            });
            use crate::net::protocol::{INPUT_HELD, INPUT_PRESSED, NetInput};
            wait(|| {
                host.send_input(NetInput {
                    aim_x: 1.,
                    flags: INPUT_HELD | INPUT_PRESSED,
                    ..Default::default()
                });
                host.poll();
                guest.poll();
                host.latest_snapshot.as_ref().unwrap().local_shots > 0
            });
            println!(
                "two seated humans, authoritative shots={}",
                host.latest_snapshot.as_ref().unwrap().local_shots
            );
            browser.cancel(&mut g, "");
            assert_eq!(crate::editor::combat::max_hp(), local_hp);
            assert_eq!(AttachmentKind::LightStock.tuning(), local_stock);
            assert!(crate::profile::current(|_| ()).is_none());
            println!("127.0.0.1 two clients: zoom=2.75 push=17 restored");
        }
        #[test]
        fn lan_loopback() {
            play(false)
        }

        #[test]
        #[ignore = "runs a full real-time match with bots"]
        fn lan_settlement() {
            play(true)
        }

        fn play(settle: bool) {
            let port = unused();
            let mut server = local(port);
            let mut browser = local(port);
            let mut custom = crate::profile::Profile::legacy();
            use crate::{
                attachments::{AttachmentKind, AttachmentSlot},
                weapon::WeaponKind,
            };
            custom.weapons.select_parts(
                WeaponKind::Frost,
                AttachmentSlot::Optic,
                AttachmentKind::Scope8.bit(),
            );
            custom.combat.max_hp = 171.;
            custom.combat.frost_starting_ammo = 11.;
            let scope = crate::profile::enter(Some(std::sync::Arc::new(custom)));
            let mut h = Some(server.host(1).unwrap());
            drop(scope);
            assert!(browser.host(2).is_err());
            wait(|| {
                pump(&mut server, &mut h);
                !server.busy()
            });
            let host = h.as_mut().unwrap();
            assert!(host.lobby.as_ref().unwrap().is_host);
            let mut g = None;
            wait(|| {
                pump(&mut browser, &mut g);
                !browser.rooms.is_empty()
            });
            let r = browser.rooms[0].clone();
            assert_eq!(r.code, host.lobby.as_ref().unwrap().code);
            assert_eq!(r.humans, 1);
            browser.rooms[0].seen -= Duration::from_secs(3);
            browser.probe(None).unwrap();
            wait(|| {
                pump(&mut browser, &mut g);
                browser.rooms[0].seen.elapsed() < INTERVAL
            });
            assert_eq!(browser.rooms.len(), 1);
            browser.rooms[0].seen -= TIMEOUT;
            pump(&mut browser, &mut g);
            assert!(browser.rooms.is_empty());
            g = Some(browser.join(&r, 2).unwrap());
            wait(|| {
                pump(&mut browser, &mut g);
                !browser.busy()
            });
            assert!(!g.as_ref().unwrap().lobby.as_ref().unwrap().is_host);
            wait(|| {
                pump(&mut browser, &mut g);
                g.as_ref().unwrap().download.profile.is_some()
            });
            assert_eq!(
                g.as_ref()
                    .unwrap()
                    .download
                    .profile
                    .as_ref()
                    .unwrap()
                    .combat
                    .max_hp,
                171.
            );
            let local_hp = crate::editor::combat::max_hp();
            {
                let settings = &g
                    .as_ref()
                    .unwrap()
                    .download
                    .profile
                    .as_ref()
                    .unwrap()
                    .weapons;
                assert!(settings.allows(WeaponKind::Frost, AttachmentKind::Scope8));
                assert!(!settings.allows(WeaponKind::Frost, AttachmentKind::Scope4));
                let _scope = crate::profile::enter(g.as_ref().unwrap().download.profile.clone());
                assert_eq!(crate::editor::combat::max_hp(), 171.);
                assert_eq!(crate::ammo::AmmoCaliber::reserve(crate::weapon::WeaponKind::Frost), 11);
            }
            browser.cancel(&mut g, "");
            assert!(g.is_none());
            assert_eq!(crate::editor::combat::max_hp(), local_hp);
            wait(|| {
                host.poll();
                host.lobby
                    .as_ref()
                    .unwrap()
                    .slots
                    .iter()
                    .filter(|s| s.is_human)
                    .count()
                    == 1
            });
            browser.input = "127.0.0.1".into();
            browser.direct(2).unwrap();
            browser.cancel(&mut g, "");
            browser.input = r.addr.to_string();
            browser.direct(2).unwrap();
            wait(|| {
                pump(&mut browser, &mut g);
                !browser.busy()
            });
            let guest = g.as_mut().unwrap();
            guest.create_room("unexpected".into(), 0, RoomConfig::default());
            guest.host_start_match();
            guest.update_player(2, Some(1), false);
            wait(|| {
                host.poll();
                host.lobby.as_ref().unwrap().slots.iter().any(|s| !s.ready)
            });
            assert!(host.pending_match_start.is_none());
            host.host_start_match();
            wait(|| {
                host.poll();
                host.last_error.as_deref() == Some("请等待来宾准备")
            });
            guest.update_player(2, Some(1), true);
            host.update_player(1, Some(0), true);
            wait(|| {
                host.poll();
                host.lobby.as_ref().unwrap().slots.iter().all(|s| s.ready)
            });
            if settle {
                use crate::net::protocol::{ClientPacket, CustomMap, encode_board_rle};
                let (side, cells) =
                    encode_board_rle(&crate::editor::board::Board::blank_with_side(24));
                host.host_set_config(RoomConfig {
                    target_kills: 5,
                    team_preset: 1,
                    ..Default::default()
                });
                for i in 0..4 {
                    host.host_add_bot(i, i % 2)
                }
                host.send(&ClientPacket::HostSetCustomMap(CustomMap {
                    side,
                    cells,
                    deployment: None,
                    spawns: vec![
                        (3, 3),
                        (19, 19),
                        (3, 19),
                        (19, 3),
                        (3, 11),
                        (19, 11),
                        (11, 3),
                        (11, 19),
                    ],
                }));
                wait(|| {
                    host.poll();
                    host.lobby.as_ref().unwrap().custom_map.is_some()
                });
            }
            let mut prev = 0;
            for round in 0..2 {
                guest.update_player(2, Some(1), true);
                wait(|| {
                    host.poll();
                    host.lobby.as_ref().unwrap().slots.iter().all(|s| s.ready)
                });
                host.host_start_match();
                wait(|| {
                    host.poll();
                    guest.poll();
                    host.pending_match_start.is_some() && guest.pending_match_start.is_some()
                });
                let a = host.pending_match_start.take().unwrap();
                let b = guest.pending_match_start.take().unwrap();
                assert_ne!(a.local_slot, b.local_slot);
                assert_eq!(a.match_id, b.match_id);
                assert!(a.match_id > prev);
                prev = a.match_id;
                for c in [&*host, &*guest] {
                    c.send_prep_action(NetPrepAction::RequestDeploy)
                }
                wait(|| {
                    host.poll();
                    guest.poll();
                    [(a.local_slot, &*host), (b.local_slot, &*guest)]
                        .iter()
                        .all(|(slot, c)| {
                            c.latest_snapshot.as_ref().is_some_and(|s| {
                                s.tick > 2
                                    && s.match_id == prev
                                    && s.fighters.iter().any(|f| f.slot == *slot && f.hp > 0.)
                            })
                        })
                });
                println!("LAN round {prev} synchronized");
                if settle && round == 0 {
                    let deadline = Instant::now() + Duration::from_secs(150);
                    loop {
                        thread::sleep(Duration::from_millis(20));
                        host.poll();
                        guest.poll();
                        let a = host.latest_snapshot.as_ref().unwrap();
                        let b = guest.latest_snapshot.as_ref().unwrap();
                        if a.match_ended && b.match_ended {
                            assert!(a.winner_team.is_some());
                            assert_eq!(a.winner_team, b.winner_team);
                            println!("LAN result at tick {} winner {:?}", a.tick, a.winner_team);
                            break;
                        }
                        assert!(Instant::now() < deadline);
                    }
                }
                host.host_return_lobby();
                wait(|| {
                    host.poll();
                    guest.poll();
                    host.pending_return_lobby && guest.pending_return_lobby
                });
            }
            server.cancel(&mut h, "");
            wait(|| {
                guest.poll();
                guest.last_error.as_deref() == Some(CLOSED)
            });
            assert_eq!(browser.update(&mut g).unwrap_err(), CLOSED);
            let mut again = Some(server.host(1).unwrap());
            wait(|| {
                pump(&mut server, &mut again);
                !server.busy()
            });
            server.cancel(&mut again, "");
            UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
        }

        #[test]
        fn lan_validation() {
            let mut l = local(unused());
            let addr = (Ipv4Addr::LOCALHOST, l.port).into();
            l.input = "example.org".into();
            assert!(l.direct(0).is_err());
            l.input = "127.0.0.1:0".into();
            assert!(l.direct(0).is_err());
            l.input = "127.0.0.1".into();
            l.direct(0).unwrap();
            let mut f = query(&l.frame).unwrap();
            assert!(query(&f[..19]).is_none());
            f[19] = 1;
            assert!(query(&f).is_none());
            f[..4].copy_from_slice(b"LBR1");
            f[14..18].copy_from_slice(b"ABCD");
            f[18] = 1;
            assert_eq!(l.parse(&f, addr).unwrap().issue(), Some("房间已满"));
            f[19] = 8;
            assert!(l.parse(&f, addr).unwrap().issue().is_none());
            assert!(l.parse(&f[..19], addr).is_none());
            assert!(l.parse(&[0; 21], addr).is_none());
            assert!(l.parse(&f, (Ipv4Addr::LOCALHOST, 0).into()).is_none());
            f[12] ^= 1;
            assert!(!l.parse(&f, addr).unwrap().compatible);
            f[4] ^= 1;
            assert!(l.parse(&f, addr).is_none());
            l.attempt.as_mut().unwrap().start -= TIMEOUT;
            assert!(l.update(&mut None).is_err());
            let nets = [(
                "192.168.1.3".parse().unwrap(),
                "255.255.255.0".parse().unwrap(),
            )];
            assert_eq!(
                broadcasts(&[nets[0], nets[0]]),
                vec![Ipv4Addr::new(192, 168, 1, 255)]
            );
            assert!(allowed("192.168.1.5:7778".parse().unwrap(), &nets));
            for a in ["192.168.2.5:7778", "192.168.1.255:7778", "8.8.8.8:7778"] {
                assert!(!allowed(a.parse().unwrap(), &nets))
            }
        }
    }
}
