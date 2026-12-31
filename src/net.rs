//! Offline hotspot transport for Lumen Brawl.
//!
//! Everything runs over plain UDP on the local network. The host is
//! authoritative: clients send small input packets and receive state snapshots
//! about 30 times per second. Discovery uses a broadcast (plus a few common
//! Android hotspot gateway addresses) so players never need to know their IP.

use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use socket2::{Domain, Protocol, Socket, Type};

use crate::game::{Game, PlayerInput};
use crate::protocol::{
    decode_client, decode_host, encode_client, encode_host, ClientMsg, HostMsg, Phase, RejectReason,
    Snapshot, DISCOVERY_PORT, GAME_TAG, MAX_PLAYERS, PROTOCOL_VERSION,
};

const HOST_NAME: &str = "LumenBrawl";
const CLIENT_TIMEOUT: Duration = Duration::from_millis(3500);
const CLIENT_STATE_TIMEOUT: Duration = Duration::from_millis(3200);
const JOIN_TIMEOUT: Duration = Duration::from_millis(5000);
const HOST_EXPIRY: Duration = Duration::from_millis(3500);
const DISCOVER_INTERVAL: Duration = Duration::from_millis(550);
const INPUT_INTERVAL: Duration = Duration::from_millis(33);
const JOIN_INTERVAL: Duration = Duration::from_millis(280);
const MAX_PACKET: usize = 2048;

fn make_socket(bind: SocketAddr) -> io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    socket.set_broadcast(true)?;
    socket.set_nonblocking(true)?;
    socket.bind(&bind.into())?;
    Ok(socket.into())
}

/// IPv4 addresses that look like a phone hotspot or a home LAN. The common
/// Android hotspot gateways are sorted to the front.
pub fn local_ipv4_addresses() -> Vec<Ipv4Addr> {
    let mut out: Vec<Ipv4Addr> = Vec::new();
    if let Ok(interfaces) = if_addrs::get_if_addrs() {
        for interface in interfaces {
            if let IpAddr::V4(ip) = interface.ip() {
                if !ip.is_loopback() && !ip.is_unspecified() && !ip.is_link_local() && ip.is_private() {
                    if !out.contains(&ip) {
                        out.push(ip);
                    }
                }
            }
        }
    }
    out.sort_by_key(|ip| hotspot_priority(*ip));
    out.truncate(3);
    out
}

fn hotspot_priority(ip: Ipv4Addr) -> u8 {
    let o = ip.octets();
    match (o[0], o[1], o[2]) {
        (192, 168, 43) => 0,
        (192, 168, 137) => 1,
        (192, 168, 49) => 2,
        (172, 20, 10) => 3,
        (192, 168, 42) => 4,
        (10, 42, 0) => 5,
        _ => 10,
    }
}

/// Addresses that get a discovery probe. A phone hotspot host answers from
/// 192.168.43.1 (or a sibling gateway); home routers forward broadcasts.
pub fn discovery_targets() -> Vec<SocketAddr> {
    let mut out: Vec<SocketAddr> = Vec::new();
    let mut push = |ip: Ipv4Addr| {
        let addr = SocketAddr::from((ip, DISCOVERY_PORT));
        if !out.contains(&addr) {
            out.push(addr);
        }
    };
    push(Ipv4Addr::BROADCAST);
    for ip in local_ipv4_addresses() {
        let o = ip.octets();
        push(Ipv4Addr::new(o[0], o[1], o[2], 255));
    }
    for gateway in [
        "192.168.43.1",
        "192.168.137.1",
        "192.168.49.1",
        "172.20.10.1",
        "192.168.42.1",
        "10.42.0.1",
    ] {
        if let Ok(ip) = gateway.parse::<Ipv4Addr>() {
            push(ip);
        }
    }
    out
}

fn random_token() -> u32 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x1234_5678);
    let pid = std::process::id() as u64;
    let mut x = nanos ^ (pid << 32) ^ 0xA5A5_5A5A_9E37_79B9;
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^= x >> 33;
    let token = (x as u32) ^ ((x >> 32) as u32);
    if token == 0 {
        1
    } else {
        token
    }
}

fn is_due(last: Option<Instant>, now: Instant, interval: Duration) -> bool {
    match last {
        None => true,
        Some(t) => now.saturating_duration_since(t) >= interval,
    }
}

#[derive(Clone, Copy, Debug)]
struct ClientEntry {
    token: u32,
    addr: SocketAddr,
    last_seen: Instant,
}

/// Host-side socket: answers discovery, admits clients in the lobby, accepts
/// their inputs and broadcasts snapshots.
pub struct HostNet {
    socket: UdpSocket,
    clients: [Option<ClientEntry>; MAX_PLAYERS],
}

impl HostNet {
    pub fn bind() -> io::Result<Self> {
        Self::bind_on(DISCOVERY_PORT)
    }

    pub fn bind_on(port: u16) -> io::Result<Self> {
        let socket = make_socket(SocketAddr::from(([0, 0, 0, 0], port)))?;
        Ok(Self {
            socket,
            clients: [None; MAX_PLAYERS],
        })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    pub fn local_ips(&self) -> Vec<Ipv4Addr> {
        local_ipv4_addresses()
    }

    pub fn client_count(&self) -> usize {
        self.clients.iter().filter(|c| c.is_some()).count()
    }

    pub fn has_client(&self, slot: usize) -> bool {
        self.clients.get(slot).map(|c| c.is_some()).unwrap_or(false)
    }

    fn send(&self, addr: SocketAddr, message: &HostMsg) {
        let bytes = encode_host(message);
        let _ = self.socket.send_to(bytes.as_bytes(), addr);
    }

    fn send_welcome(&self, slot: usize, token: u32, target: u8) {
        let Some(entry) = self.clients.get(slot).and_then(|c| *c) else {
            return;
        };
        self.send(
            entry.addr,
            &HostMsg::Welcome {
                slot: slot as u8,
                token,
                target,
            },
        );
    }

    fn send_state_to(&self, game: &Game, slot: usize) {
        let Some(entry) = self.clients.get(slot).and_then(|c| *c) else {
            return;
        };
        self.send(entry.addr, &HostMsg::State(game.snapshot()));
    }

    /// Read and answer all pending packets. Call this before ticking the game.
    pub fn poll(&mut self, game: &mut Game, now: Instant) {
        let mut buf = [0u8; MAX_PACKET];
        for _ in 0..128 {
            let (len, src) = match self.socket.recv_from(&mut buf) {
                Ok(value) => value,
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            };
            let Ok(text) = std::str::from_utf8(&buf[..len]) else {
                continue;
            };
            let Some(message) = decode_client(text) else {
                continue;
            };
            match message {
                ClientMsg::Discover => {
                    self.send(
                        src,
                        &HostMsg::Info {
                            name: HOST_NAME.to_owned(),
                            players: game.human_count().min(MAX_PLAYERS) as u8,
                            max: MAX_PLAYERS as u8,
                            phase: game.phase(),
                        },
                    );
                }
                ClientMsg::Join { token } => self.handle_join(game, src, token, now),
                ClientMsg::Input {
                    token,
                    ax,
                    ay,
                    dash,
                    ..
                } => {
                    if let Some(slot) = self.find_client(token, src) {
                        if let Some(entry) = self.clients[slot].as_mut() {
                            entry.addr = src;
                            entry.last_seen = now;
                        }
                        game.set_input(slot, PlayerInput { axis: [ax, ay], dash });
                    }
                }
            }
        }
    }

    fn find_client(&self, token: u32, src: SocketAddr) -> Option<usize> {
        self.clients.iter().position(|entry| {
            entry
                .map(|c| c.token == token && c.addr.ip() == src.ip())
                .unwrap_or(false)
        })
    }

    fn handle_join(&mut self, game: &mut Game, src: SocketAddr, token: u32, now: Instant) {
        // Same phone + same token: the WELCOME was probably lost. Repeat it.
        if let Some(slot) = self.find_client(token, src) {
            if let Some(entry) = self.clients[slot].as_mut() {
                entry.addr = src;
                entry.last_seen = now;
            }
            let target = game.target_rounds();
            self.send_welcome(slot, token, target);
            self.send_state_to(game, slot);
            return;
        }

        // The app was reopened on the same phone while the old slot is still
        // waiting in the lobby. Adopt the new token instead of leaking a slot.
        if let Some(slot) = self
            .clients
            .iter()
            .position(|entry| entry.map(|c| c.addr.ip() == src.ip()).unwrap_or(false))
        {
            if game.phase() == Phase::Lobby {
                if let Some(entry) = self.clients[slot].as_mut() {
                    entry.token = token;
                    entry.addr = src;
                    entry.last_seen = now;
                }
                game.remove_player(slot);
                game.join_player(slot);
                let target = game.target_rounds();
                self.send_welcome(slot, token, target);
                self.send_state_to(game, slot);
                return;
            }
            self.send(src, &HostMsg::Reject(RejectReason::Busy));
            return;
        }

        if game.phase() != Phase::Lobby {
            self.send(src, &HostMsg::Reject(RejectReason::Busy));
            return;
        }
        let Some(slot) = game.find_free_slot() else {
            self.send(src, &HostMsg::Reject(RejectReason::Full));
            return;
        };
        if !game.join_player(slot) {
            self.send(src, &HostMsg::Reject(RejectReason::Full));
            return;
        }
        self.clients[slot] = Some(ClientEntry {
            token,
            addr: src,
            last_seen: now,
        });
        let target = game.target_rounds();
        self.send_welcome(slot, token, target);
        self.send_state_to(game, slot);
    }

    fn evict_idle(&mut self, game: &mut Game, now: Instant) {
        for slot in 0..MAX_PLAYERS {
            let expired = self.clients[slot]
                .map(|c| now.saturating_duration_since(c.last_seen) > CLIENT_TIMEOUT)
                .unwrap_or(false);
            if expired {
                self.clients[slot] = None;
                game.remove_player(slot);
            }
        }
    }

    /// Remove silent clients, then send a fresh snapshot to everyone.
    pub fn broadcast_state(&mut self, game: &mut Game, now: Instant) {
        self.evict_idle(game, now);
        let bytes = encode_host(&HostMsg::State(game.snapshot())).into_bytes();
        for entry in self.clients.iter().flatten() {
            let _ = self.socket.send_to(&bytes, entry.addr);
        }
    }
}

#[derive(Clone, Debug)]
pub struct DiscoveredHost {
    pub addr: SocketAddr,
    pub players: u8,
    pub max: u8,
    pub phase: Phase,
    pub last_seen: Instant,
}

/// Client-side socket. It doubles as the discovery scanner and the game peer.
pub struct ClientNet {
    socket: UdpSocket,
    token: u32,
    host: Option<SocketAddr>,
    joined: bool,
    slot: Option<usize>,
    target: u8,
    state: Option<Snapshot>,
    hosts: Vec<DiscoveredHost>,
    last_discover: Option<Instant>,
    last_join: Option<Instant>,
    join_deadline: Option<Instant>,
    last_input: Option<Instant>,
    last_state: Option<Instant>,
    seq: u32,
    axis: [f32; 2],
    dash_pending: bool,
    notice: Option<String>,
}

impl ClientNet {
    pub fn bind() -> io::Result<Self> {
        let socket = make_socket(SocketAddr::from(([0, 0, 0, 0], 0)))?;
        Ok(Self {
            socket,
            token: random_token(),
            host: None,
            joined: false,
            slot: None,
            target: 3,
            state: None,
            hosts: Vec::new(),
            last_discover: None,
            last_join: None,
            join_deadline: None,
            last_input: None,
            last_state: None,
            seq: 0,
            axis: [0.0, 0.0],
            dash_pending: false,
            notice: None,
        })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    /// Start (or restart) looking for hosts on the local network.
    pub fn begin_scan(&mut self, _now: Instant) {
        self.host = None;
        self.joined = false;
        self.slot = None;
        self.state = None;
        self.hosts.clear();
        self.last_discover = None;
        self.last_join = None;
        self.join_deadline = None;
        self.last_input = None;
        self.last_state = None;
        self.dash_pending = false;
        self.notice = None;
    }

    pub fn rescan(&mut self) {
        if self.joined {
            return;
        }
        self.host = None;
        self.slot = None;
        self.state = None;
        self.hosts.clear();
        self.last_discover = None;
        self.last_join = None;
        self.join_deadline = None;
        self.last_state = None;
        self.notice = None;
    }

    /// Try to join a specific host (a discovered address or a typed IP).
    pub fn join(&mut self, host: SocketAddr, now: Instant) {
        self.host = Some(host);
        self.joined = false;
        self.slot = None;
        self.state = None;
        self.hosts.clear();
        self.last_join = None;
        self.join_deadline = Some(now + JOIN_TIMEOUT);
        self.last_input = None;
        self.last_state = None;
        self.dash_pending = false;
        self.seq = 0;
        self.token = random_token();
        self.notice = None;
    }

    /// Cancel an ongoing join attempt and go back to scanning.
    pub fn cancel_join(&mut self, now: Instant) {
        if self.joined {
            return;
        }
        self.host = None;
        self.slot = None;
        self.state = None;
        self.last_discover = Some(now);
        self.last_join = None;
        self.join_deadline = None;
        self.last_state = None;
    }

    pub fn set_input(&mut self, axis: [f32; 2], dash: bool) {
        let mut v = PlayerInput::from_axis(macroquad::math::vec2(axis[0], axis[1]), false).axis_vec();
        if !v.x.is_finite() || !v.y.is_finite() {
            v = macroquad::math::Vec2::ZERO;
        }
        self.axis = [v.x, v.y];
        self.dash_pending |= dash;
        if !self.joined {
            self.dash_pending = false;
        }
    }

    /// Periodic work: scan for hosts, retry JOIN, send INPUT, enforce timeouts.
    pub fn update(&mut self, now: Instant) {
        if self.joined {
            if let Some(host) = self.host {
                if is_due(self.last_input, now, INPUT_INTERVAL) {
                    let message = encode_client(&ClientMsg::Input {
                        token: self.token,
                        seq: self.seq,
                        ax: self.axis[0],
                        ay: self.axis[1],
                        dash: self.dash_pending,
                    });
                    if self.socket.send_to(message.as_bytes(), host).is_ok() {
                        self.dash_pending = false;
                        self.seq = self.seq.wrapping_add(1);
                    }
                    self.last_input = Some(now);
                }
            }
            if let Some(last) = self.last_state {
                if now.saturating_duration_since(last) > CLIENT_STATE_TIMEOUT {
                    self.drop_connection("Koneksi ke host terputus.");
                }
            }
            return;
        }

        if let Some(host) = self.host {
            if let Some(deadline) = self.join_deadline {
                if now >= deadline {
                    let message = "Host tidak merespons. Pastikan hotspot dan IP benar.";
                    self.drop_connection(message);
                    return;
                }
            }
            if is_due(self.last_join, now, JOIN_INTERVAL) {
                let message = encode_client(&ClientMsg::Join { token: self.token });
                let _ = self.socket.send_to(message.as_bytes(), host);
                self.last_join = Some(now);
            }
            return;
        }

        // Scanning for hosts.
        if is_due(self.last_discover, now, DISCOVER_INTERVAL) {
            let message = encode_client(&ClientMsg::Discover);
            for target in discovery_targets() {
                let _ = self.socket.send_to(message.as_bytes(), target);
            }
            self.last_discover = Some(now);
        }
        self.hosts
            .retain(|host| now.saturating_duration_since(host.last_seen) <= HOST_EXPIRY);
    }

    fn drop_connection(&mut self, message: &str) {
        self.host = None;
        self.joined = false;
        self.slot = None;
        self.state = None;
        self.last_join = None;
        self.join_deadline = None;
        self.last_input = None;
        self.last_state = None;
        self.dash_pending = false;
        self.notice = Some(message.to_owned());
    }

    /// Read and apply all pending packets.
    pub fn poll(&mut self, now: Instant) {
        let mut buf = [0u8; MAX_PACKET];
        for _ in 0..128 {
            let (len, src) = match self.socket.recv_from(&mut buf) {
                Ok(value) => value,
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            };
            let Ok(text) = std::str::from_utf8(&buf[..len]) else {
                continue;
            };
            let Some(message) = decode_host(text) else {
                continue;
            };
            match message {
                HostMsg::Info {
                    players,
                    max,
                    phase,
                    ..
                } => {
                    // Discovery replies are only useful while scanning.
                    if self.host.is_some() {
                        continue;
                    }
                    if let Some(entry) = self.hosts.iter_mut().find(|h| h.addr == src) {
                        entry.players = players;
                        entry.max = max;
                        entry.phase = phase;
                        entry.last_seen = now;
                    } else {
                        self.hosts.push(DiscoveredHost {
                            addr: src,
                            players,
                            max,
                            phase,
                            last_seen: now,
                        });
                    }
                }
                HostMsg::Welcome {
                    slot,
                    token,
                    target,
                } => {
                    let from_expected_host = self
                        .host
                        .map(|h| h.ip() == src.ip())
                        .unwrap_or(false);
                    if from_expected_host && token == self.token && (slot as usize) < MAX_PLAYERS {
                        self.host = Some(src);
                        self.joined = true;
                        self.slot = Some(slot as usize);
                        self.target = target.clamp(1, 9);
                        self.last_state = Some(now);
                        self.join_deadline = None;
                        self.notice = None;
                    }
                }
                HostMsg::Reject(reason) => {
                    let from_expected_host = self
                        .host
                        .map(|h| h.ip() == src.ip())
                        .unwrap_or(false);
                    if from_expected_host {
                        let message = match reason {
                            RejectReason::Busy => "Host sedang bertanding. Coba lagi sebentar.",
                            RejectReason::Full => "Room penuh (maksimal 4 pemain).",
                            RejectReason::Version => "Versi aplikasi berbeda. Pakai APK yang sama.",
                        };
                        self.drop_connection(message);
                    }
                }
                HostMsg::State(snapshot) => {
                    let from_expected_host = self
                        .host
                        .map(|h| h.ip() == src.ip())
                        .unwrap_or(false);
                    if self.joined && from_expected_host {
                        self.host = Some(src);
                        self.last_state = Some(now);
                        self.target = snapshot.target.clamp(1, 9);
                        self.state = Some(snapshot);
                    }
                }
            }
        }
    }

    pub fn hosts(&self) -> &[DiscoveredHost] {
        &self.hosts
    }

    pub fn is_joined(&self) -> bool {
        self.joined
    }

    pub fn is_joining(&self) -> bool {
        self.host.is_some() && !self.joined
    }

    pub fn joining_host(&self) -> Option<SocketAddr> {
        if self.joined {
            None
        } else {
            self.host
        }
    }

    pub fn slot(&self) -> Option<usize> {
        self.slot
    }

    pub fn state(&self) -> Option<&Snapshot> {
        self.state.as_ref()
    }

    pub fn host_addr(&self) -> Option<SocketAddr> {
        self.host
    }

    pub fn target(&self) -> u8 {
        self.target
    }

    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }
}

/// True when the protocol tag in this build matches the wire format.
pub fn protocol_is_compatible() -> bool {
    GAME_TAG == "L1" && PROTOCOL_VERSION == 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use macroquad::math::vec2;

    fn loopback(host: &HostNet) -> SocketAddr {
        let addr = host.local_addr().unwrap();
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), addr.port())
    }

    fn pump(host: &mut HostNet, game: &mut Game, client: &mut ClientNet, ticks: usize) {
        for _ in 0..ticks {
            let now = Instant::now();
            host.poll(game, now);
            host.broadcast_state(game, now);
            client.update(now);
            client.poll(now);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn client_joins_gets_state_sends_input_and_plays() {
        let mut game = Game::new_host(41);
        let mut host = HostNet::bind_on(0).expect("bind host");
        let host_addr = loopback(&host);
        let mut client = ClientNet::bind().expect("bind client");
        let mut now = Instant::now();
        client.join(host_addr, now);

        // Join handshake.
        let mut joined = false;
        for _ in 0..80 {
            now = Instant::now();
            host.poll(&mut game, now);
            host.broadcast_state(&mut game, now);
            client.update(now);
            client.poll(now);
            if client.is_joined() {
                joined = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(joined, "client did not join; notice = {:?}", client.take_notice());
        assert_eq!(client.slot(), Some(1));
        assert_eq!(host.client_count(), 1);
        assert_eq!(game.human_count(), 2);
        let lobby = client.state().cloned().expect("lobby state arrives on join");
        assert_eq!(lobby.phase, Phase::Lobby);
        assert_eq!(lobby.active_count(), 2);

        // Host starts the match; after the countdown the client should see Playing.
        assert!(game.start_match());
        for i in 0..240 {
            if i == 0 {
                game.set_input(0, PlayerInput::from_axis(vec2(0.0, 0.0), false));
            }
            pump(&mut host, &mut game, &mut client, 1);
            game.tick(crate::game::TICK);
            if let Some(state) = client.state() {
                if state.phase == Phase::Playing {
                    break;
                }
            }
        }
        let playing = client.state().cloned().expect("state");
        assert_eq!(playing.phase, Phase::Playing, "client never saw Playing");
        assert_eq!(playing.players[1].kind, crate::protocol::KIND_HUMAN);
        assert!(playing.players[1].alive);

        // Hold the stick to the right and check that the authoritative host
        // moves our remote player to the right.
        client.set_input([1.0, 0.0], false);
        let start_x = playing.players[1].x;
        let mut latest = playing;
        for _ in 0..45 {
            pump(&mut host, &mut game, &mut client, 1);
            game.set_input(0, PlayerInput::from_axis(vec2(0.0, 0.0), false));
            game.tick(crate::game::TICK);
            pump(&mut host, &mut game, &mut client, 1);
            if let Some(state) = client.state() {
                latest = state.clone();
            }
        }
        assert!(
            latest.players[1].x > start_x + 0.05,
            "client input should move the player: start_x={start_x}, now={}",
            latest.players[1].x
        );
    }

    #[test]
    fn host_answers_discovery_and_client_lists_the_host() {
        let mut game = Game::new_host(42);
        let mut host = HostNet::bind_on(0).expect("bind host");
        let host_addr = loopback(&host);
        host.poll(&mut game, Instant::now());

        // Raw discovery probe, as a phone on the hotspot would send.
        let probe = UdpSocket::bind("127.0.0.1:0").unwrap();
        probe.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
        probe
            .send_to(encode_client(&ClientMsg::Discover).as_bytes(), host_addr)
            .unwrap();
        std::thread::sleep(Duration::from_millis(5));
        host.poll(&mut game, Instant::now());
        let mut buf = [0u8; 512];
        let (len, _) = probe.recv_from(&mut buf).expect("host should answer discovery");
        let reply = decode_host(std::str::from_utf8(&buf[..len]).unwrap()).unwrap();
        match reply {
            HostMsg::Info { players, max, phase, .. } => {
                assert_eq!(players, 1);
                assert_eq!(max, 4);
                assert_eq!(phase, Phase::Lobby);
            }
            other => panic!("unexpected discovery reply: {other:?}"),
        }

        // Client-side: feed an Info packet from a fake host and check the list.
        let client = ClientNet::bind().unwrap();
        let client_addr = client.local_addr().unwrap();
        let fake = UdpSocket::bind("127.0.0.1:0").unwrap();
        let info = encode_host(&HostMsg::Info {
            name: HOST_NAME.into(),
            players: 1,
            max: 4,
            phase: Phase::Lobby,
        });
        fake.send_to(info.as_bytes(), client_addr).unwrap();
        std::thread::sleep(Duration::from_millis(5));
        let mut client = client;
        client.poll(Instant::now());
        assert_eq!(client.hosts().len(), 1);
        assert_eq!(client.hosts()[0].addr, fake.local_addr().unwrap());
        assert_eq!(client.hosts()[0].players, 1);
        assert_eq!(client.hosts()[0].phase, Phase::Lobby);
    }

    #[test]
    fn busy_host_rejects_a_second_client_and_explains_why() {
        let mut game = Game::new_host(43);
        assert!(game.join_player(1));
        assert!(game.start_match());
        let mut host = HostNet::bind_on(0).expect("bind host");
        let host_addr = loopback(&host);

        let mut client = ClientNet::bind().unwrap();
        client.join(host_addr, Instant::now());
        let mut notice = None;
        for _ in 0..80 {
            let now = Instant::now();
            // HostNet::poll receives the JOIN and sends the busy rejection.
            host.poll(&mut game, now);
            client.update(now);
            client.poll(now);
            notice = client.take_notice();
            if notice.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let notice = notice.expect("joining a busy host must produce a notice");
        assert!(notice.contains("bertanding"), "unexpected notice: {notice}");
        assert!(!client.is_joined());
        assert_eq!(client.slot(), None);
    }

    #[test]
    fn silent_clients_are_removed_after_the_timeout() {
        let mut game = Game::new_host(44);
        let mut host = HostNet::bind_on(0).unwrap();
        let host_addr = loopback(&host);
        let mut client = ClientNet::bind().unwrap();
        client.join(host_addr, Instant::now());
        for _ in 0..60 {
            pump(&mut host, &mut game, &mut client, 1);
            if client.is_joined() {
                break;
            }
        }
        assert!(client.is_joined());
        assert_eq!(game.human_count(), 2);

        let future = Instant::now() + Duration::from_secs(6);
        host.broadcast_state(&mut game, future);
        assert_eq!(host.client_count(), 0);
        assert_eq!(game.human_count(), 1);
        assert_eq!(game.phase(), Phase::Lobby);

        // The client also notices that snapshots stopped arriving.
        client.update(future);
        assert!(!client.is_joined());
        let notice = client.take_notice().expect("client timeout notice");
        assert!(notice.contains("terputus"), "unexpected notice: {notice}");
    }

    #[test]
    fn displacement_is_bounded_and_input_is_clamped() {
        let mut client = ClientNet::bind().unwrap();
        client.set_input([99.0, -99.0], false);
        assert!(client.axis[0] <= 1.0 && client.axis[0] >= 0.0);
        assert!(client.axis[1] <= 0.0 && client.axis[1] >= -1.0);
        client.set_input([0.0, 0.0], true);
        assert!(!client.dash_pending, "dash cannot be queued while not in a room");
    }

    #[test]
    fn protocol_constant_matches_build() {
        assert!(protocol_is_compatible());
    }
}
