use crate::net::protocol::{
    ClientPacket, LobbySnapshot, MAX_PACKET_BYTES, MatchInit, NetEvent, NetInput, NetPrepAction,
    RoomConfig, RoomSummary, ServerPacket, WorldSnapshot, decode_packet, encode_packet,
};
use std::{
    net::{SocketAddr, ToSocketAddrs, UdpSocket},
    time::Instant,
};

pub struct NetClient {
    socket: UdpSocket,
    server_addr: SocketAddr,
    pub server_label: String,
    started_at: Instant,
    last_ping_sent: Instant,
    last_recv_at: Instant,
    in_match: bool,
    recover_at: Instant,
    pub ping_ms: u16,
    pub connected: bool,
    pub last_error: Option<String>,
    pub rooms: Vec<RoomSummary>,
    pub lobby: Option<LobbySnapshot>,
    pub pending_match_start: Option<MatchInit>,
    pub latest_snapshot: Option<WorldSnapshot>,
    pub pending_return_lobby: bool,
    pub input_seq: u32,
    pending_switch: Option<(u32, u8)>,
    pending_jump: Option<u32>,
    pub last_event_id: u32,
    pub new_events: Vec<NetEvent>,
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
        let socket = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("UDP 绑定失败: {e}"))?;
        socket
            .set_nonblocking(true)
            .map_err(|e| format!("设置非阻塞失败: {e}"))?;
        let now = Instant::now();
        let mut client = Self {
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
            last_error: None,
            rooms: Vec::new(),
            lobby: None,
            pending_match_start: None,
            latest_snapshot: None,
            pending_return_lobby: false,
            input_seq: 0,
            pending_switch: None,
            pending_jump: None,
            last_event_id: 0,
            new_events: Vec::new(),
            recv_buf: vec![0u8; MAX_PACKET_BYTES],
        };
        client.send_ping();
        client.request_room_list();
        Ok(client)
    }

    fn now_ms(&self) -> u32 {
        self.started_at.elapsed().as_millis() as u32
    }

    pub fn send(&self, pkt: &ClientPacket) {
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

    pub fn request_room_list(&self) {
        self.send(&ClientPacket::ListRooms);
    }

    pub fn create_room(&mut self, nickname: String, skin: u8, config: RoomConfig) {
        self.last_error = None;
        self.send(&ClientPacket::CreateRoom {
            nickname,
            skin,
            config,
        });
    }

    pub fn join_room(&mut self, code: String, nickname: String, skin: u8) {
        self.last_error = None;
        self.send(&ClientPacket::JoinRoom {
            code,
            nickname,
            skin,
        });
    }

    pub fn leave_room(&mut self) {
        self.send(&ClientPacket::LeaveRoom);
        self.in_match = false;
        self.lobby = None;
        self.latest_snapshot = None;
        self.pending_match_start = None;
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
        // A newer movement sample can overtake the selection packet. Carry
        // the newest selection until a snapshot acknowledges that sequence.
        if input.flags & crate::net::protocol::INPUT_BLOCKED != 0 {
            self.pending_switch = None;
            input.switch_slot = 255;
        } else if input.switch_slot < 4 {
            self.pending_switch = Some((input.seq, input.switch_slot));
        }
        if let Some((seq, slot)) = self.pending_switch {
            input.switch_seq = seq;
            input.switch_slot = slot;
        }
        use crate::net::protocol::{INPUT_BLOCKED, INPUT_JUMP};
        if input.flags & INPUT_BLOCKED != 0 {
            self.pending_jump = None;
            input.flags &= !INPUT_JUMP;
        } else if input.flags & INPUT_JUMP != 0 {
            self.pending_jump = Some(input.seq);
        }
        if let Some(seq) = self.pending_jump {
            input.flags |= INPUT_JUMP;
            input.jump_seq = seq;
        }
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
        loop {
            match self.socket.recv_from(&mut self.recv_buf) {
                Ok((len, from)) => {
                    if from != self.server_addr {
                        continue;
                    }
                    let Some(pkt) = decode_packet::<ServerPacket>(&self.recv_buf[..len]) else {
                        continue;
                    };
                    self.last_recv_at = Instant::now();
                    self.connected = true;
                    match pkt {
                        ServerPacket::Pong { client_time_ms } => {
                            let rtt = self.now_ms().wrapping_sub(client_time_ms);
                            self.ping_ms = rtt.min(9999) as u16;
                        }
                        ServerPacket::RoomList(list) => {
                            self.rooms = list;
                        }
                        ServerPacket::Error(msg) => {
                            self.last_error = Some(msg);
                        }
                        ServerPacket::Lobby(snap) => {
                            self.lobby = Some(snap);
                        }
                        ServerPacket::MatchStart(init) => {
                            if self.in_match
                                || self.lobby.as_ref().is_none_or(|l| l.code != init.room_code)
                            {
                                continue;
                            }
                            self.in_match = true;
                            self.pending_switch = None;
                            self.pending_jump = None;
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
                                if self.pending_switch.is_some_and(|(seq, _)| seq <= snap.ack_input_seq) {
                                    self.pending_switch = None;
                                }
                                if self.pending_jump.is_some_and(|seq| seq <= snap.ack_input_seq) {
                                    self.pending_jump = None;
                                }
                                self.latest_snapshot = Some(snap);
                            }
                        }
                        ServerPacket::ReturnedToLobby(snap) => {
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
        if self.in_match && Instant::now() >= self.recover_at {
            self.recover_at = Instant::now() + std::time::Duration::from_secs(2);
            self.send(&ClientPacket::RecoverMatch);
        }
        if self.connected && self.last_recv_at.elapsed().as_secs_f32() > 8.0 {
            self.connected = false;
        }
    }

    pub fn take_events(&mut self) -> Vec<NetEvent> {
        std::mem::take(&mut self.new_events)
    }
}
