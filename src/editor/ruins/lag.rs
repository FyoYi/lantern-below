//! Test-only UDP hop for the pilot. Keep the join/profile exchange clean,
//! then impair both directions from the first real jump request onward.
use crate::net::{client::NetClient, protocol::*};
use std::{
    net::{SocketAddr, UdpSocket},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub(super) struct Relay {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<Stats>>,
}

#[derive(Default, Debug)]
pub(super) struct Stats {
    pub lost_edges: usize,
    pub lost: usize,
    pub repeated: usize,
    pub reordered: usize,
}

impl Relay {
    pub fn start(server: SocketAddr) -> (Self, NetClient, SocketAddr) {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let addr = socket.local_addr().unwrap();
        let client = NetClient::connect(&addr.to_string()).unwrap();
        let player = SocketAddr::from(([127, 0, 0, 1], client.socket.local_addr().unwrap().port()));
        let flag = Arc::new(AtomicBool::new(false));
        let stop = flag.clone();
        let worker = thread::spawn(move || {
            let mut stats = Stats::default();
            let mut buf = [0; 65535];
            let mut delayed = Vec::new();
            let mut serial = 0;
            let mut last = [0; 2];
            let mut enabled = false;
            while !flag.load(Ordering::Relaxed) {
                while let Ok((size, from)) = socket.recv_from(&mut buf) {
                    let outbound = from == player;
                    assert!(outbound || from == server);
                    let to = if outbound { server } else { player };
                    let data = &buf[..size];
                    if outbound
                        && stats.lost_edges < 3
                        && let Some(ClientPacket::Input(input)) = decode_packet(data)
                        && input.flags & INPUT_JUMP != 0
                    {
                        enabled = true;
                        stats.lost_edges += 1;
                        continue;
                    }
                    if !enabled {
                        socket.send_to(data, to).unwrap();
                        continue;
                    }
                    serial += 1;
                    if serial % 17 == 0 {
                        stats.lost += 1;
                        continue;
                    }
                    let now = Instant::now();
                    let delay = Duration::from_millis(35 + serial * 67 % 86);
                    delayed.push((now + delay, to, data.to_vec(), serial));
                    if serial % 11 == 0 {
                        // Arrival well after the chute has been armed also exercises
                        // rejection of duplicates outside the sender's edge TTL.
                        stats.repeated += 1;
                        delayed.push((now + Duration::from_millis(640), to, data.to_vec(), serial));
                    }
                }
                let now = Instant::now();
                delayed.retain(|(due, to, bytes, id)| {
                    if now < *due {
                        return true;
                    }
                    let index = usize::from(*to == player);
                    if *id < last[index] {
                        stats.reordered += 1;
                    }
                    last[index] = last[index].max(*id);
                    socket.send_to(bytes, to).unwrap();
                    false
                });
                thread::sleep(Duration::from_millis(1));
            }
            stats
        });
        (
            Self {
                stop,
                worker: Some(worker),
            },
            client,
            addr,
        )
    }
    pub fn finish(mut self) -> Stats {
        self.stop.store(true, Ordering::Relaxed);
        self.worker.take().unwrap().join().unwrap()
    }
}
impl Drop for Relay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
