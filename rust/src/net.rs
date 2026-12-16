//! Online play over WebSockets. One player hosts (player 0); the others join
//! with the host's address. Each computer simulates its own car and sends its
//! state 20 times a second. The host is the referee (see referee.rs): it
//! drops impossible states, rewrites the race progress with its own count,
//! and is the only one to announce finish times.
//!
//! Messages are JSON text frames tagged by "t", the same in the C# port
//! (../csharp/Net.cs), so Rust and C# players can race together:
//!   hello   {name, car, color, version}        client -> host
//!   welcome {id}                               host -> client
//!   reject  {reason}                           host -> client
//!   lobby   {players: [{id,name,car,color}], map, laps}
//!   start   {players, map, laps}               host -> all
//!   state   {id, x, z, h, vx, vz, yaw, steer, cp, brake, slide}
//!   finish  {id, time}                         host -> all (official; ignored from clients)
//!   bye     {id}

use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};
use crate::race::COUNTDOWN;
use crate::referee::{Referee, Verdict};
use tungstenite::{Message, WebSocket};

pub const PORT: u16 = 47820;
/// 2: the host referees positions and finish times.
pub const VERSION: u32 = 2;
pub const MAX_PLAYERS: usize = 6;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PlayerInfo {
    pub id: u8,
    pub name: String,
    pub car: usize,
    pub color: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Msg {
    Hello { name: String, car: usize, color: usize, version: u32 },
    Welcome { id: u8 },
    Reject { reason: String },
    Lobby { players: Vec<PlayerInfo>, map: usize, laps: usize },
    Start { players: Vec<PlayerInfo>, map: usize, laps: usize },
    State { id: u8, x: f32, z: f32, h: f32, vx: f32, vz: f32, yaw: f32, steer: f32, cp: f32, brake: bool, slide: f32 },
    Finish { id: u8, time: f32 },
    Bye { id: u8 },
}

/// What the game needs to know.
#[derive(Clone, Debug, PartialEq)]
pub enum NetEvent {
    Joined(u8),
    Lobby { players: Vec<PlayerInfo>, map: usize, laps: usize },
    Start { players: Vec<PlayerInfo>, map: usize, laps: usize },
    State(Msg),
    Finish { id: u8, time: f32 },
    Left(u8),
    Rejected(String),
    Disconnected(String),
}

/// Inside a connection thread: what it reports to the game thread.
enum Wire {
    Msg(Msg),
    Closed,
}

/// Runs one WebSocket: sends what arrives on `out`, forwards what it reads.
fn pump(mut ws: WebSocket<TcpStream>, out: Receiver<String>, inbox: Sender<Wire>) {
    let _ = ws.get_ref().set_read_timeout(Some(Duration::from_millis(4)));
    let _ = ws.get_ref().set_nodelay(true);
    loop {
        loop {
            match out.try_recv() {
                Ok(text) => {
                    if ws.send(Message::text(text)).is_err() {
                        let _ = inbox.send(Wire::Closed);
                        return;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    let _ = ws.close(None);
                    let _ = ws.flush();
                    return;
                }
            }
        }
        match ws.read() {
            Ok(Message::Text(t)) => {
                if let Ok(m) = serde_json::from_str::<Msg>(t.as_str()) {
                    if inbox.send(Wire::Msg(m)).is_err() {
                        return;
                    }
                }
            }
            Ok(Message::Close(_)) => {
                let _ = inbox.send(Wire::Closed);
                return;
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => {
                let _ = inbox.send(Wire::Closed);
                return;
            }
        }
    }
}

fn encode(m: &Msg) -> String {
    serde_json::to_string(m).unwrap_or_default()
}

struct Peer {
    info: Option<PlayerInfo>,
    tx: Sender<String>,
    rx: Receiver<Wire>,
    alive: bool,
}

pub struct Host {
    pub me: PlayerInfo,
    peers: Vec<Peer>,
    new_peers: Receiver<(Sender<String>, Receiver<Wire>)>,
    next_id: u8,
    pub map: usize,
    pub laps: usize,
    pub racing: bool,
    referee: Option<Referee>,
    race_start: Instant,
}

pub struct Client {
    pub id: Option<u8>,
    tx: Sender<String>,
    rx: Receiver<Wire>,
    closed: bool,
}

pub enum Net {
    Host(Host),
    Client(Client),
}

impl Host {
    /// Listens on all interfaces; fails when the port is taken.
    pub fn start(me: PlayerInfo, map: usize, laps: usize, port: u16) -> Result<Host, String> {
        let listener = TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("port {port} : {e}"))?;
        let (peer_tx, new_peers) = channel();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let peer_tx = peer_tx.clone();
                thread::spawn(move || {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    let Ok(ws) = tungstenite::accept(stream) else { return };
                    let (out_tx, out_rx) = channel();
                    let (in_tx, in_rx) = channel();
                    if peer_tx.send((out_tx, in_rx)).is_ok() {
                        pump(ws, out_rx, in_tx);
                    }
                });
            }
        });
        Ok(Host { me: PlayerInfo { id: 0, ..me }, peers: Vec::new(), new_peers, next_id: 1, map, laps, racing: false, referee: None, race_start: Instant::now() })
    }

    pub fn players(&self) -> Vec<PlayerInfo> {
        let mut list = vec![self.me.clone()];
        list.extend(self.peers.iter().filter(|p| p.alive).filter_map(|p| p.info.clone()));
        list
    }

    fn broadcast(&self, m: &Msg, except: Option<u8>) {
        let text = encode(m);
        for p in self.peers.iter().filter(|p| p.alive) {
            if let Some(info) = &p.info {
                if Some(info.id) != except {
                    let _ = p.tx.send(text.clone());
                }
            }
        }
    }

    pub fn send_lobby(&self) {
        self.broadcast(&Msg::Lobby { players: self.players(), map: self.map, laps: self.laps }, None);
    }

    pub fn start_race(&mut self) {
        self.racing = true;
        let players = self.players();
        self.referee = Some(Referee::new(self.map, self.laps, &players));
        self.race_start = Instant::now();
        self.broadcast(&Msg::Start { players, map: self.map, laps: self.laps }, None);
    }

    /// Back to the lobby after a race: new players may join again.
    pub fn end_race(&mut self) {
        self.racing = false;
        self.referee = None;
        self.send_lobby();
    }

    pub fn poll(&mut self) -> Vec<NetEvent> {
        let mut events = Vec::new();
        while let Ok((tx, rx)) = self.new_peers.try_recv() {
            self.peers.push(Peer { info: None, tx, rx, alive: true });
        }
        let mut lobby_changed = false;
        for k in 0..self.peers.len() {
            loop {
                let wire = match self.peers[k].rx.try_recv() {
                    Ok(w) => w,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => Wire::Closed,
                };
                match wire {
                    Wire::Closed => {
                        if self.peers[k].alive {
                            self.peers[k].alive = false;
                            if let Some(info) = self.peers[k].info.clone() {
                                self.broadcast(&Msg::Bye { id: info.id }, None);
                                events.push(NetEvent::Left(info.id));
                                lobby_changed = true;
                            }
                        }
                        break;
                    }
                    Wire::Msg(Msg::Hello { name, car, color, version }) if self.peers[k].info.is_none() => {
                        let count = self.players().len();
                        let reason = if version != VERSION {
                            Some("version différente du jeu".to_string())
                        } else if self.racing {
                            Some("une course est en cours".to_string())
                        } else if count >= MAX_PLAYERS {
                            Some("la partie est pleine".to_string())
                        } else {
                            None
                        };
                        if let Some(reason) = reason {
                            let _ = self.peers[k].tx.send(encode(&Msg::Reject { reason }));
                            self.peers[k].alive = false;
                            break;
                        }
                        let id = self.next_id;
                        self.next_id = self.next_id.wrapping_add(1).max(1);
                        let name = crate::profile::clean_name(&name);
                        self.peers[k].info = Some(PlayerInfo { id, name, car: car.min(2), color: color % crate::cars::PAINTS.len() });
                        let _ = self.peers[k].tx.send(encode(&Msg::Welcome { id }));
                        events.push(NetEvent::Joined(id));
                        lobby_changed = true;
                    }
                    Wire::Msg(Msg::State { x, z, h, vx, vz, yaw, steer, cp, brake, slide, .. }) => {
                        // a client may only speak for itself
                        let Some(id) = self.peers[k].info.as_ref().map(|i| i.id) else { continue };
                        let clock = self.race_start.elapsed().as_secs_f32() - COUNTDOWN;
                        let verdict = match &mut self.referee {
                            Some(r) => r.observe(id, macroquad::math::vec2(x, z), clock),
                            None => Verdict::Accept { progress: cp },
                        };
                        let progress = match verdict {
                            Verdict::Accept { progress } | Verdict::Finished { progress, .. } => progress,
                            Verdict::Drop => continue,
                            Verdict::Kick => {
                                let _ = self.peers[k].tx.send(encode(&Msg::Reject { reason: "positions incohérentes".into() }));
                                self.peers[k].alive = false;
                                self.broadcast(&Msg::Bye { id }, None);
                                events.push(NetEvent::Left(id));
                                lobby_changed = true;
                                break;
                            }
                        };
                        let m = Msg::State { id, x, z, h, vx, vz, yaw, steer, cp: progress, brake, slide };
                        self.broadcast(&m, Some(id));
                        events.push(NetEvent::State(m));
                        if let Verdict::Finished { time, .. } = verdict {
                            // the official time goes to everybody, the finisher included
                            self.broadcast(&Msg::Finish { id, time }, None);
                            events.push(NetEvent::Finish { id, time });
                        }
                    }
                    // finish times come from the referee, never from the clients
                    Wire::Msg(Msg::Finish { .. }) => {}
                    Wire::Msg(_) => {}
                }
            }
        }
        self.peers.retain(|p| p.alive);
        if lobby_changed && !self.racing {
            self.send_lobby();
        }
        if lobby_changed {
            events.push(NetEvent::Lobby { players: self.players(), map: self.map, laps: self.laps });
        }
        events
    }
}

impl Client {
    /// Connects to `addr` ("192.168.1.20" or "host:port") and says hello.
    pub fn connect(addr: &str, name: &str, car: usize, color: usize) -> Result<Client, String> {
        let with_port = if addr.contains(':') { addr.to_string() } else { format!("{addr}:{PORT}") };
        let target: SocketAddr = with_port
            .to_socket_addrs()
            .map_err(|e| format!("adresse invalide : {e}"))?
            .next()
            .ok_or("adresse invalide")?;
        let stream = TcpStream::connect_timeout(&target, Duration::from_secs(3)).map_err(|e| format!("connexion impossible : {e}"))?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let (ws, _) = tungstenite::client(format!("ws://{with_port}/"), stream).map_err(|e| format!("poignée de main refusée : {e}"))?;
        let (out_tx, out_rx) = channel();
        let (in_tx, in_rx) = channel();
        thread::spawn(move || pump(ws, out_rx, in_tx));
        let _ = out_tx.send(encode(&Msg::Hello { name: name.to_string(), car, color, version: VERSION }));
        Ok(Client { id: None, tx: out_tx, rx: in_rx, closed: false })
    }

    pub fn poll(&mut self) -> Vec<NetEvent> {
        let mut events = Vec::new();
        loop {
            let wire = match self.rx.try_recv() {
                Ok(w) => w,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => Wire::Closed,
            };
            match wire {
                Wire::Closed => {
                    if !self.closed {
                        self.closed = true;
                        events.push(NetEvent::Disconnected("l'hôte a fermé la partie".into()));
                    }
                    break;
                }
                Wire::Msg(Msg::Welcome { id }) => {
                    self.id = Some(id);
                    events.push(NetEvent::Joined(id));
                }
                Wire::Msg(Msg::Reject { reason }) => {
                    self.closed = true;
                    events.push(NetEvent::Rejected(reason));
                }
                Wire::Msg(Msg::Lobby { players, map, laps }) => events.push(NetEvent::Lobby { players, map, laps }),
                Wire::Msg(Msg::Start { players, map, laps }) => events.push(NetEvent::Start { players, map, laps }),
                Wire::Msg(m @ Msg::State { .. }) => events.push(NetEvent::State(m)),
                Wire::Msg(Msg::Finish { id, time }) => events.push(NetEvent::Finish { id, time }),
                Wire::Msg(Msg::Bye { id }) => events.push(NetEvent::Left(id)),
                Wire::Msg(Msg::Hello { .. }) => {}
            }
        }
        events
    }
}

impl Net {
    pub fn my_id(&self) -> Option<u8> {
        match self {
            Net::Host(_) => Some(0),
            Net::Client(c) => c.id,
        }
    }

    pub fn poll(&mut self) -> Vec<NetEvent> {
        match self {
            Net::Host(h) => h.poll(),
            Net::Client(c) => c.poll(),
        }
    }

    /// Sends a message from this player (the host relays it to everybody).
    pub fn send(&self, m: &Msg) {
        match self {
            Net::Host(h) => h.broadcast(m, None),
            Net::Client(c) => {
                let _ = c.tx.send(encode(m));
            }
        }
    }
}

/// This computer's address on the local network, to tell the other players.
pub fn lan_ip() -> Option<String> {
    // connecting a UDP socket sends nothing; it only picks the outgoing interface
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where grid slot `slot` of map `map` is: the only place a car may be before the start.
    pub(crate) fn grid_spot(map: usize, slot: usize) -> macroquad::math::Vec2 {
        let m = &crate::maps::maps()[map];
        let track = crate::track::Track::new(&m.shape, m.width);
        let (idx, lane) = crate::world::grid_slot(&track, slot);
        track.lateral(idx, lane)
    }

    /// Polls the host and one client until the client sees an event that matches.
    fn wait_for(host: &mut Net, net: &mut Net, what: impl Fn(&NetEvent) -> bool) -> Option<NetEvent> {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(3) {
            let _ = host.poll();
            for e in net.poll() {
                if what(&e) {
                    return Some(e);
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
        None
    }

    #[test]
    fn messages_use_the_shared_json_shape() {
        let m = Msg::State { id: 2, x: 1.5, z: -3.0, h: 0.5, vx: 0.0, vz: 10.0, yaw: 0.1, steer: -0.2, cp: 1.25, brake: true, slide: 0.0 };
        let text = encode(&m);
        assert!(text.starts_with(r#"{"t":"state","id":2,"x":1.5"#), "{text}");
        let hello: Msg = serde_json::from_str(r#"{"name":"Ana","t":"hello","car":1,"color":4,"version":1}"#).unwrap();
        assert_eq!(hello, Msg::Hello { name: "Ana".into(), car: 1, color: 4, version: 1 });
    }

    /// A host and two clients on this computer: join, lobby, start, states relayed.
    #[test]
    fn host_and_clients_talk_over_loopback() {
        let port = 47900;
        let me = PlayerInfo { id: 0, name: "Hôte".into(), car: 0, color: 0 };
        let mut host = Net::Host(Host::start(me, 1, 3, port).unwrap());
        let addr = format!("127.0.0.1:{port}");
        let mut a = Net::Client(Client::connect(&addr, "Alice", 1, 2).unwrap());
        assert_eq!(wait_for(&mut host, &mut a, |e| matches!(e, NetEvent::Joined(_))), Some(NetEvent::Joined(1)));
        let mut b = Net::Client(Client::connect(&addr, "Bob", 2, 5).unwrap());
        assert_eq!(wait_for(&mut host, &mut b, |e| matches!(e, NetEvent::Joined(_))), Some(NetEvent::Joined(2)));
        let lobby = wait_for(&mut host, &mut a, |e| matches!(e, NetEvent::Lobby { players, .. } if players.len() == 3)).expect("lobby");
        if let NetEvent::Lobby { players, map, laps } = lobby {
            assert_eq!((map, laps), (1, 3));
            assert_eq!(players[2].name, "Bob");
        }
        if let Net::Host(h) = &mut host {
            h.start_race();
        }
        assert!(wait_for(&mut host, &mut b, |e| matches!(e, NetEvent::Start { .. })).is_some());

        // a state far from Bob's grid box is dropped; one on it goes through the
        // host to Alice, with Bob's id forced and the host's own progress
        let grid = grid_spot(1, 2);
        b.send(&Msg::State { id: 9, x: grid.x + 300.0, z: grid.y, h: 0.0, vx: 0.0, vz: 0.0, yaw: 0.0, steer: 0.0, cp: 2.9, brake: false, slide: 0.0 });
        b.send(&Msg::State { id: 9, x: grid.x, z: grid.y, h: 0.0, vx: 0.0, vz: 0.0, yaw: 0.0, steer: 0.0, cp: 2.9, brake: false, slide: 0.0 });
        // a client cannot announce its own finish
        b.send(&Msg::Finish { id: 2, time: 1.0 });
        let t0 = Instant::now();
        let mut got = Vec::new();
        let mut finish = false;
        while t0.elapsed() < Duration::from_millis(600) {
            let _ = host.poll();
            for e in a.poll() {
                match e {
                    NetEvent::State(Msg::State { id, x, cp, .. }) => got.push((id, x, cp)),
                    NetEvent::Finish { .. } => finish = true,
                    _ => {}
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!((got[0].0, got[0].1), (2, grid.x));
        assert!(got[0].2 < 0.0, "progress not rewritten: {}", got[0].2);
        assert!(!finish);

        // a late player is turned away during the race
        let mut late = Net::Client(Client::connect(&addr, "Tard", 0, 0).unwrap());
        let t0 = Instant::now();
        let mut rejected = false;
        while !rejected && t0.elapsed() < Duration::from_secs(3) {
            let _ = host.poll();
            rejected = late.poll().iter().any(|e| matches!(e, NetEvent::Rejected(_)));
            thread::sleep(Duration::from_millis(5));
        }
        assert!(rejected);

        // Bob leaves: Alice hears about it
        drop(b);
        let t0 = Instant::now();
        let mut left = false;
        while !left && t0.elapsed() < Duration::from_secs(3) {
            let _ = host.poll();
            left = a.poll().iter().any(|e| *e == NetEvent::Left(2));
            thread::sleep(Duration::from_millis(5));
        }
        assert!(left);
    }

    /// Cross-port check with the C# build (run by hand, see README):
    ///   TORQUE_PROBE=host:47910 cargo test --release probe -- --ignored --nocapture
    ///   TORQUE_PROBE=join:127.0.0.1:47910 ...
    /// The other side runs `torque-circuit --net-test join 127.0.0.1:47910` (or `host 47910`).
    #[test]
    #[ignore]
    fn probe() {
        let spec = std::env::var("TORQUE_PROBE").expect("TORQUE_PROBE=host:PORT or join:ADDR");
        let (role, arg) = spec.split_once(':').expect("role:arg");
        let ok = if role == "host" { probe_host(arg.parse().unwrap()) } else { probe_join(arg) };
        assert!(ok, "probe {role} failed");
        println!("probe {role}: OK");
    }

    fn probe_host(port: u16) -> bool {
        let me = PlayerInfo { id: 0, name: "Rust".into(), car: 0, color: 0 };
        let mut host = Net::Host(Host::start(me, 2, 1, port).unwrap());
        let t0 = Instant::now();
        let (mut started, mut got_state, mut got_finish) = (false, false, false);
        while t0.elapsed() < Duration::from_secs(20) && !got_state {
            for e in host.poll() {
                println!("host <- {e:?}");
                match e {
                    NetEvent::Joined(_) if !started => {
                        if let Net::Host(h) = &mut host {
                            h.start_race();
                        }
                        started = true;
                    }
                    // the client's grid box, with the host's progress (before the line: below 0)
                    NetEvent::State(Msg::State { x, cp, .. }) if x == grid_spot(2, 1).x && cp < 0.0 => got_state = true,
                    // the client's own finish is never accepted
                    NetEvent::Finish { .. } => got_finish = true,
                    _ => {}
                }
            }
            if started {
                host.send(&Msg::State { id: 0, x: 1.5, z: -2.0, h: 0.25, vx: 3.0, vz: 4.0, yaw: 0.0, steer: 0.0, cp: 0.5, brake: false, slide: 0.0 });
            }
            thread::sleep(Duration::from_millis(50));
        }
        // the client's fake finish would arrive with its states: wait for it a moment
        let t1 = Instant::now();
        while t1.elapsed() < Duration::from_millis(500) {
            got_finish |= host.poll().iter().any(|e| matches!(e, NetEvent::Finish { .. }));
            thread::sleep(Duration::from_millis(20));
        }
        got_state && !got_finish
    }

    fn probe_join(addr: &str) -> bool {
        let mut net = Net::Client(Client::connect(addr, "Rust", 1, 3).unwrap());
        let t0 = Instant::now();
        let (mut racing, mut got_state) = (false, false);
        while t0.elapsed() < Duration::from_secs(20) && !got_state {
            for e in net.poll() {
                println!("join <- {e:?}");
                match e {
                    NetEvent::Start { players, map, laps } => racing = players.len() == 2 && map == 2 && laps == 1,
                    NetEvent::State(Msg::State { id: 0, x, .. }) if x == 1.5 => got_state = true,
                    _ => {}
                }
            }
            if racing {
                let id = net.my_id().unwrap_or(0);
                // slot 1 of map 2: where the host expects this car before the start
                let grid = grid_spot(2, 1);
                net.send(&Msg::State { id, x: grid.x, z: grid.y, h: 0.0, vx: 0.0, vz: 0.0, yaw: 0.0, steer: 0.0, cp: 0.25, brake: true, slide: 0.0 });
                net.send(&Msg::Finish { id, time: 12.5 });
            }
            thread::sleep(Duration::from_millis(50));
        }
        thread::sleep(Duration::from_millis(300));
        got_state
    }
}
