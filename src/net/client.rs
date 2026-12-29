use crate::net::protocol::{
    ClientPacket, LobbySnapshot, MAX_PACKET_BYTES, MatchInit, NetEvent, NetInput, NetPrepAction,
    RoomConfig, ServerPacket, WorldSnapshot, decode_packet, encode_packet,
};
use super::directory::{Browser, Entry, Status, State};
use std::{
    net::{SocketAddr, ToSocketAddrs, UdpSocket},
    time::Instant,
};

#[derive(Default)]
struct Edges {
    // jump, reload, trigger press and selection share a short real-time TTL.
    pending: [Option<(u32, Instant)>; 4],
    slot: u8,
}

impl Edges {
    fn carry(&mut self, input: &mut NetInput, now: Instant) {
        use crate::net::protocol::{INPUT_BLOCKED, INPUT_JUMP, INPUT_RELOAD, INPUT_PRESSED};
        if input.flags & INPUT_BLOCKED != 0 {
            *self = Self::default();
            input.flags &= !(INPUT_JUMP | INPUT_RELOAD | INPUT_PRESSED);
            input.switch_slot = 255;
            return;
        }
        if input.switch_slot < 4 {
            self.slot = input.switch_slot;
            self.pending[1] = None;
            self.pending[2] = None;
        }
        for (i, (flag, id)) in [(INPUT_JUMP, &mut input.jump_seq),
            (INPUT_RELOAD, &mut input.reload_seq), (INPUT_PRESSED, &mut input.press_seq),
            (0, &mut input.switch_seq)].into_iter().enumerate() {
            let edge = &mut self.pending[i];
            if input.flags & flag != 0 || (i == 3 && input.switch_slot < 4) {
                *edge = Some((input.seq, now));
            }
            if let Some((seq, at)) = *edge {
                if now.duration_since(at).as_millis() >= 250 {
                    *edge = None;
                    continue;
                }
                *id = seq;
                input.flags |= flag;
                if i == 3 { input.switch_slot = self.slot; }
            }
        }
    }
}

pub struct NetClient {
    pub download: crate::transfer::Download,
    profile_started: Option<Instant>,
    upload: Option<(Instant, ClientPacket, u32, Vec<u8>)>,
    pub(crate) socket: UdpSocket,
    server_addr: SocketAddr,
    pub server_label: String,
    started_at: Instant,
    last_ping_sent: Instant,
    last_recv_at: Instant,
    in_match: bool,
    recover_at: Instant,
    pub ping_ms: u16,
    pub connected: bool,
    pub valley_v2: bool,
    pub last_error: Option<String>,
    pub rooms: Vec<Entry>,
    browser: Browser,
    entering: Option<(Instant, Option<String>)>,
    pub lobby: Option<LobbySnapshot>,
    pub pending_match_start: Option<MatchInit>,
    pub latest_snapshot: Option<WorldSnapshot>,
    pub pending_return_lobby: bool,
    pub input_seq: u32,
    match_id: u64,
    edges: Edges,
    pub last_event_id: u32,
    pub new_events: Vec<NetEvent>,
    assembly: super::protocol::WorldAssembly,
    recv_buf: Vec<u8>,
}

impl NetClient {
    pub fn connect(addr_str: &str) -> Result<Self, String> {
        let trimmed = addr_str.trim();
        let resolved = trimmed
            .to_socket_addrs()
            .map_err(|e| format!("无法解析服务器地址 {trimmed}: {e}"))?
            .find(|a| a.is_ipv4())
            .ok_or_else(|| format!("未找到 IPv4 地址: {trimmed}"))?;
        let bind = if resolved.ip().is_loopback() { "127.0.0.1:0" } else { "0.0.0.0:0" };
        let socket = UdpSocket::bind(bind).map_err(|e| format!("UDP 绑定失败: {e}"))?;
        socket
            .set_nonblocking(true)
            .map_err(|e| format!("设置非阻塞失败: {e}"))?;
        let now = Instant::now();
        let mut client = Self {
            profile_started: None,
            download: Default::default(),
            upload: None,
            socket,
            server_addr: resolved,
            server_label: trimmed.to_owned(),
            started_at: now,
            last_ping_sent: now,
            last_recv_at: now,
            in_match: false,
            recover_at: now,
            ping_ms: 0,
            connected: false,
            valley_v2: false,
            last_error: None,
            rooms: Vec::new(),
            browser: Browser::default(),
            entering: None,
            lobby: None,
            pending_match_start: None,
            latest_snapshot: None,
            pending_return_lobby: false,
            input_seq: 0,
            match_id: 0,
            edges: Edges::default(),
            last_event_id: 0,
            new_events: Vec::new(),
            assembly: Default::default(),
            recv_buf: vec![0u8; MAX_PACKET_BYTES],
        };
        client.send_ping();
        Ok(client)
    }

    fn now_ms(&self) -> u32 {
        self.started_at.elapsed().as_millis() as u32
    }

    pub fn send(&self, pkt: &ClientPacket) {
        if matches!(pkt, ClientPacket::CreateRoom { .. } | ClientPacket::JoinRoom { .. })
            || (matches!(pkt, ClientPacket::Ping { .. }) && self.lobby.is_some()) {
            self.send(&ClientPacket::ValleyV2);
        }
        if let Some(bytes) = encode_packet(pkt) {
            let _ = self.socket.send_to(&bytes, self.server_addr);
        }
    }

    pub fn send_ping(&mut self) {
        self.last_ping_sent = Instant::now();
        self.send(&ClientPacket::Ping {
            client_time_ms: self.now_ms(),
        });
    }

    #[cfg(feature="review")]
    pub fn review_directory(&mut self){
        self.connected=true;
        self.browser.status=super::directory::Status::Ready;
        self.rooms=vec![super::directory::Entry{code:"GBVH".into(),host:"River".into(),players:4,spectators:0,capacity:16,bots:0,survival:true,control_point:false,frost:false,custom:true,map_players:16,state:super::directory::State::Open}];
    }
    pub fn request_room_list(&mut self) {
        if self.connected && self.lobby.is_none() && !self.in_match {
            self.browser.refresh_after_change();
        }
    }

    pub fn directory_status(&self) -> Status {
        self.browser.status
    }

    pub fn entering_room(&self) -> bool {
        self.entering.is_some()
    }

    pub fn join_listed(&mut self, code: &str, nickname: String, skin: u8) -> bool {
        if !self.connected || self.entering_room() || self.lobby.is_some() || self.in_match
            || !matches!(self.browser.status, Status::Ready | Status::Loading)
            || !self
                .rooms
                .iter()
                .any(|r| r.code == code && matches!(r.state, State::Open | State::Playing))
        {
            return false;
        }
        self.join_as(
            code.to_owned(),
            nickname,
            skin,
            self.rooms
                .iter()
                .any(|r| r.code == code && r.state == State::Playing),
        );
        true
    }

    pub fn create_room(&mut self, nickname: String, skin: u8, config: RoomConfig) {
        self.last_error = None;
        if self.lobby.is_none() {
            self.entering = Some((Instant::now(), None));
        }
        let p =
            crate::profile::current(Clone::clone).unwrap_or_else(crate::profile::Profile::legacy);
        let profile_crc = p.crc();
        let pkt = ClientPacket::CreateRoom {
            profile_name:crate::profile::Store(crate::balance::config_root().join("profiles")).active().unwrap_or_else(||"Default".into()),
            nickname,
            skin,
            config,
            profile_crc,
        };
        let wire = p.compress();
        crate::transfer::send(&self.socket, self.server_addr, 1, profile_crc, &wire);
        self.send(&pkt);
        self.upload = Some((Instant::now(), pkt, profile_crc, wire));
    }

    pub fn join_room(&mut self, code: String, nickname: String, skin: u8) {
        self.join_as(code, nickname, skin, false)
    }
    pub fn join_as(&mut self, code: String, nickname: String, skin: u8, spectate: bool) {
        self.profile_started = None;
        self.download = Default::default();
        self.last_error = None;
        self.entering = Some((
            Instant::now(),
            Some(super::protocol::sanitize_room_code(&code)),
        ));
        self.send(&ClientPacket::JoinRoom {
            spectate,
            code,
            nickname,
            skin,
        });
    }

    pub fn leave_room(&mut self) {
        self.profile_started = None;
        self.download = Default::default();
        self.upload = None;
        self.send(&ClientPacket::LeaveRoom);
        self.entering = None;
        self.browser = Browser::default();
        self.rooms.clear();
        self.in_match = false;
        self.lobby = None;
        self.latest_snapshot = None;
        self.pending_match_start = None;
        self.pending_return_lobby = false;
        self.last_event_id = 0;
    }

    pub fn update_player(&self, skin: u8, team: Option<u8>, ready: bool) {
        self.send(&ClientPacket::UpdatePlayer { skin, team, ready });
    }

    pub fn host_set_config(&self, config: RoomConfig) {
        self.send(&ClientPacket::HostSetConfig { config });
    }

    pub fn host_add_bot(&self, bot_preset: u8, team: u8) {
        self.send(&ClientPacket::HostAddBot { bot_preset, team });
    }

    pub fn host_remove_slot(&self, slot: u8) {
        self.send(&ClientPacket::HostRemoveSlot { slot });
    }

    pub fn host_start_match(&self) {
        self.send(&ClientPacket::HostStartMatch);
    }

    pub fn host_return_lobby(&self) {
        self.send(&ClientPacket::HostReturnLobby);
    }

    pub fn send_input(&mut self, mut input: NetInput) -> u32 {
        self.input_seq = self.input_seq.wrapping_add(1);
        input.seq = self.input_seq;
        input.match_id = self.match_id;
        self.edges.carry(&mut input, Instant::now());
        input.ack_event_id = self.last_event_id;
        self.send(&ClientPacket::Input(input));
        self.input_seq
    }

    pub fn send_prep_action(&self, action: NetPrepAction) {
        self.send(&ClientPacket::PrepAction(action));
    }

    pub fn poll(&mut self) {
        if self.last_ping_sent.elapsed().as_secs_f32() >= 1.5 {
            self.send_ping();
        }
        for _ in 0..128 {
            match self.socket.recv_from(&mut self.recv_buf) {
                Ok((len, from)) => {
                    if from != self.server_addr {
                        continue;
                    }
                    let bytes = &self.recv_buf[..len];
                    if self
                        .download
                        .receive(bytes, self.lobby.as_ref().map(|l| l.profile_crc))
                    {
                        continue;
                    }
                    if Browser::reply(bytes) {
                        if let Some(entries) = self.browser.accept(bytes) {
                            self.rooms = entries;
                        }
                        continue;
                    }
                    if bytes.len() >= 6 && bytes[..4] == super::protocol::PROTOCOL_MAGIC.to_le_bytes()
                        && bytes[4..6] != super::protocol::PROTOCOL_VERSION.to_le_bytes()
                    {
                        self.last_error = Some(format!("联机版本不兼容，请将双方更新至 v{}",super::protocol::PROTOCOL_VERSION));
                        self.entering = None;
                        continue;
                    }
                    let packet = if let Some(raw) = self.assembly.receive(bytes) {
                        super::protocol::decode_limited::<ServerPacket>(
                            &raw,
                            super::protocol::MAX_WORLD,
                        )
                    } else {
                        decode_packet::<ServerPacket>(bytes)
                    };
                    let Some(pkt) = packet else {
                        continue;
                    };
                    if matches!(pkt, ServerPacket::RoomList(_)) { continue; }
                    self.last_recv_at = Instant::now();
                    self.connected = true;
                    match pkt {
                        ServerPacket::ValleyV2 => self.valley_v2=true,
                        ServerPacket::Lobby(ref s) | ServerPacket::ReturnedToLobby(ref s) if s.custom_map.as_ref().is_some_and(|m| m.side==193) => {
                            self.leave_room();
                            self.last_error=Some("房主使用旧版河谷，请更新服务端".into());
                        }
                        ServerPacket::MatchStart(ref m) if m.board_side==193 => {
                            self.leave_room();
                            self.last_error=Some("旧版河谷无法联机，请更新服务端".into());
                        }
                        ServerPacket::Pong { client_time_ms } => {
                            let rtt = self.now_ms().wrapping_sub(client_time_ms);
                            self.ping_ms = rtt.min(9999) as u16;
                        }
                        ServerPacket::RoomList(_) => continue,
                        ServerPacket::Error(msg) => {
                            if msg == "已被房主移出房间" {
                                self.lobby = None;
                                self.download = crate::transfer::Download::default();
                                self.profile_started = None;
                            }
                            if self.entering.take().is_some() {
                                self.browser.refresh_after_change();
                            }
                            self.last_error = Some(msg);
                        }
                        ServerPacket::Lobby(snap) => {
                            if self.entering.as_ref().map_or_else(
                                || self.lobby.as_ref().is_none_or(|l| l.code != snap.code),
                                |(_, expected)| expected.as_ref().is_some_and(|code| *code != snap.code)
                            ) { continue; }
                            self.entering = None;
                            self.browser = Browser::default();
                            self.rooms.clear();
                            self.lobby = Some(snap);
                        }
                        ServerPacket::MatchStart(init) => {
                            // Leaving a survival seat forfeits it. A subsequent explicit
                            // spectator join gets a fresh slot in the same running match.
                            let returning = init.spectator && self.lobby.as_ref().is_some_and(|l|
                                l.in_match && l.your_slot == init.local_slot &&
                                l.slots.iter().any(|s|s.slot==l.your_slot && s.spectator));
                            if self.in_match || init.match_id < self.match_id
                                || (init.match_id == self.match_id && !returning)
                                || self.lobby.as_ref().is_none_or(|l| l.code != init.room_code || l.your_slot!=init.local_slot)
                            {
                                continue;
                            }
                            self.in_match = true;
                            self.match_id = init.match_id;
                            self.edges = Edges::default();
                            self.recover_at = Instant::now() + std::time::Duration::from_secs(2);
                            self.last_event_id = 0;
                            self.new_events.clear();
                            self.latest_snapshot = None;
                            self.pending_return_lobby = false;
                            self.pending_match_start = Some(init);
                        }
                        ServerPacket::Snapshot(snap) => {
                            if !self.in_match {
                                if self.lobby.is_some() && Instant::now() >= self.recover_at {
                                    self.recover_at =
                                        Instant::now() + std::time::Duration::from_secs(1);
                                    self.send(&ClientPacket::RecoverMatch);
                                }
                                continue;
                            }
                            if snap.match_id != self.match_id { continue; }
                            let accept = self
                                .latest_snapshot
                                .as_ref()
                                .is_none_or(|prev| snap.tick >= prev.tick);
                            if accept {
                                self.recover_at =
                                    Instant::now() + std::time::Duration::from_secs(2);
                                for ev in &snap.events {
                                    if ev.id > self.last_event_id {
                                        self.last_event_id = ev.id;
                                        self.new_events.push(*ev);
                                    }
                                }
                                if snap.prep_timer > 0. || !snap.fighters.iter().any(|f| f.slot == snap.local_slot && f.hp > 0.) {
                                    self.edges = Edges::default();
                                }
                                // Transport acknowledgement only. Action outcomes come from
                                // local_motion, active slot, reload phase and shot counter.
                                for edge in &mut self.edges.pending {
                                    if edge.is_some_and(|(seq, _)| seq <= snap.ack_input_seq) {
                                        *edge = None;
                                    }
                                }
                                self.latest_snapshot = Some(snap);
                            }
                        }
                        ServerPacket::ReturnedToLobby(snap) => {
                            if self.lobby.as_ref().is_none_or(|l| l.code != snap.code) { continue; }
                            self.in_match = false;
                            self.pending_match_start = None;
                            self.new_events.clear();
                            self.lobby = Some(snap);
                            self.latest_snapshot = None;
                            self.pending_return_lobby = true;
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
        if let Some(l) = &self.lobby {
            self.upload = None;
            self.download
                .poll(&self.socket, self.server_addr, l.profile_crc);
            if self.download.profile.is_none()
                && self
                    .profile_started
                    .get_or_insert_with(Instant::now)
                    .elapsed()
                    .as_secs()
                    >= 8
            {
                self.leave_room();
                self.last_error = Some("房主配置同步超时，请重新加入".into());
            }
        } else if self.entering.is_some()
            && let Some((t, pkt, id, wire)) = &self.upload
            && t.elapsed().as_millis() > 450
        {
            crate::transfer::send(&self.socket, self.server_addr, 1, *id, wire);
            self.send(pkt);
            self.upload.as_mut().unwrap().0 = Instant::now();
        }
        if self.in_match && Instant::now() >= self.recover_at {
            self.recover_at = Instant::now() + std::time::Duration::from_secs(2);
            self.send(&ClientPacket::RecoverMatch);
        }
        if self.last_recv_at.elapsed().as_secs_f32() > 8.0 {
            self.connected = false;
            self.profile_started = None;
            self.download = Default::default();
            self.upload = None;
            self.entering = None;
            self.rooms.clear();
            self.browser = Browser::default();
            self.browser.status = Status::Offline;
        }
        if self.entering.as_ref().is_some_and(|(t, _)| t.elapsed().as_secs() >= 4) {
            self.leave_room();
            self.last_error = Some("进入房间超时，请重试".into());
        }
        if self.connected && self.lobby.is_none() && !self.in_match && self.entering.is_none()
            && let Some(query) = self.browser.tick()
        {
            let _ = self.socket.send_to(&query, self.server_addr);
        }
        if self.browser.status == Status::Timeout {
            // A later retry must not make the last failed view actionable.
            self.rooms.clear();
        }
    }

    pub fn take_events(&mut self) -> Vec<NetEvent> {
        std::mem::take(&mut self.new_events)
    }
}


#[test]
fn server_authoritative_edges_expire_without_ack_and_survive_reordering() {
    use crate::net::protocol::{INPUT_RELOAD, INPUT_JUMP, INPUT_PRESSED};
    let mut edges = Edges::default();
    let now = Instant::now();
    let flags = INPUT_RELOAD | INPUT_JUMP | INPUT_PRESSED;
    let mut first = NetInput { seq: 3, flags, switch_slot: 1, ..Default::default() };
    edges.carry(&mut first, now);
    let mut retry = NetInput { seq: 5, ..Default::default() };
    edges.carry(&mut retry, now + std::time::Duration::from_millis(210));
    retry.filter_edges(2);
    assert_eq!((retry.flags, retry.switch_slot), (flags, 1));
    retry.filter_edges(3);
    assert_eq!((retry.flags, retry.switch_slot), (0, 255));
    let mut expired = NetInput { seq: 6, ..Default::default() };
    edges.carry(&mut expired, now + std::time::Duration::from_millis(251));
    assert_eq!((expired.flags, expired.switch_slot), (0, 255));
}
