//! Online play over WebSockets. One player hosts (player 0); the others join
//! with the host's address. Each computer simulates its own car and sends its
//! state 20 times a second. The host is the referee (see referee.rs): it
//! drops impossible states, rewrites the race progress with its own count,
//! and is the only one to announce finish times.
//!
//! Messages are JSON text frames tagged by "t":
//!   hello   {name, car, color, livery, version} client -> host
//!   welcome {id}                               host -> client
//!   reject  {reason}                           host -> client
//!   lobby   {players: [{id,name,car,color,livery}], map, laps}
//!   start   {players, map, laps}               host -> all
//!   state   {id, x, z, h, vx, vz, yaw, steer, cp, brake, slide, ts}
//!   finish  {id, time}                         host -> all (official; ignored from clients)
//!   bye     {id}
//!   ping    {ms}  /  pong {ms}                 both ways, once a second
//!
//! "ts" is the sender's race clock: the receiver plays remote cars a little
//! in the past, between two known states (see race.rs, sample_remote). The
//! pings measure the round trip and notice a peer that went silent.

use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use crate::cars::{Livery, CAR_COUNT};
use crate::race::COUNTDOWN;
use crate::referee::{Referee, Verdict};
use crate::track::Layout;
use tungstenite::{Message, WebSocket};

pub const PORT: u16 = 47820;
/// 2: the host referees positions and finish times.
/// 3: pings, timeouts, and the sender's clock in each state.
/// 4: race options (layout, weather, collisions) in the lobby and start messages.
/// 8: liveries with colours of one's own, finishes and the workshop's parts.
/// 9: three more cars (Sabre V12, Comet RX, Mesa TT).
/// 10: two more cars (Orca 20V, Vela Spider).
/// 11: two more cars (Wren 1.0T, Draco V10).
pub const VERSION: u32 = 11;
/// UDP port where hosts answer "who is there?" on the local network.
pub const DISCOVERY_PORT: u16 = 47821;
/// A player silent this long (seconds) is shown to the host as not answering.
pub const SILENT_AFTER: f32 = 2.0;
pub const MAX_PLAYERS: usize = 6;
/// Seconds between two pings, each way.
pub const PING_EVERY: f32 = 1.0;
/// Seconds of silence after which the other side counts as gone.
pub const TIMEOUT: f32 = 6.0;
/// Seconds a new connection has to say hello.
pub const HELLO_TIMEOUT: f32 = 5.0;
/// Seconds between two states of the local car (20 a second).
pub const SEND_EVERY: f32 = 0.05;
/// The one-way delay taken into account is at most this (seconds).
pub const MAX_ONE_WAY: f32 = 0.25;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PlayerInfo {
    pub id: u8,
    pub name: String,
    pub car: usize,
    pub color: usize,
    /// secondary paint, design, rims, headlights (missing: the car's own look)
    #[serde(default)]
    pub livery: Livery,
}

/// What the host chose besides the circuit and the laps.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct NetOptions {
    pub layout: Layout,
    /// index in `race::WEATHERS`
    pub weather: usize,
    pub collisions: bool,
}

impl Default for NetOptions {
    fn default() -> Self {
        NetOptions { layout: Layout::default(), weather: 0, collisions: true }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Msg {
    Hello {
        name: String,
        car: usize,
        color: usize,
        #[serde(default)]
        livery: Livery,
        version: u32,
    },
    Welcome { id: u8 },
    Reject { reason: String },
    Lobby {
        players: Vec<PlayerInfo>,
        map: usize,
        laps: usize,
        #[serde(default)]
        opts: NetOptions,
    },
    Start {
        players: Vec<PlayerInfo>,
        map: usize,
        laps: usize,
        #[serde(default)]
        opts: NetOptions,
    },
    State {
        id: u8,
        x: f32,
        z: f32,
        h: f32,
        vx: f32,
        vz: f32,
        yaw: f32,
        steer: f32,
        cp: f32,
        brake: bool,
        slide: f32,
        #[serde(default)]
        ts: f32,
    },
    Finish { id: u8, time: f32 },
    Bye { id: u8 },
    Ping { ms: u64 },
    Pong { ms: u64 },
}

/// What the game needs to know.
#[derive(Clone, Debug, PartialEq)]
pub enum NetEvent {
    Joined(u8),
    Lobby { players: Vec<PlayerInfo>, map: usize, laps: usize, opts: NetOptions },
    Start { players: Vec<PlayerInfo>, map: usize, laps: usize, opts: NetOptions },
    State(Msg),
    Finish { id: u8, time: f32 },
    Left(u8),
    Rejected(String),
    /// The whole sentence to show.
    Disconnected(String),
}

/// Inside a connection thread: what it reports to the game thread.
enum Wire {
    /// the connection is up (client side)
    Open,
    Msg(Msg),
    Closed,
    /// the connection never came up (client side)
    Failed(String),
}

/// Sends what is still queued (a "reject", say), then closes politely: a
/// moment for the other side's close, so no unread byte turns into a reset.
fn shut(mut ws: WebSocket<TcpStream>, out: &Receiver<String>) {
    while let Ok(text) = out.try_recv() {
        if ws.send(Message::text(text)).is_err() {
            return;
        }
    }
    let _ = ws.close(None);
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(500) {
        let _ = ws.flush();
        match ws.read() {
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => break,
        }
    }
}

/// Runs one WebSocket: sends what arrives on `out`, forwards what it reads.
fn pump(mut ws: WebSocket<TcpStream>, out: Receiver<String>, inbox: Sender<Wire>) {
    // a short read timeout: this thread also sends, between two reads
    let _ = ws.get_ref().set_read_timeout(Some(Duration::from_millis(2)));
    // a peer that stops reading must not hold this thread forever
    let _ = ws.get_ref().set_write_timeout(Some(Duration::from_secs(3)));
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
                    shut(ws, &out);
                    return;
                }
            }
        }
        match ws.read() {
            Ok(Message::Text(t)) => {
                if let Ok(m) = serde_json::from_str::<Msg>(t.as_str()) {
                    if inbox.send(Wire::Msg(m)).is_err() {
                        // the game let this peer go: what it still had to say goes out first
                        shut(ws, &out);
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

/// Milliseconds since `epoch`, for pings.
fn ms_since(epoch: Instant) -> u64 {
    epoch.elapsed().as_millis() as u64
}

/// Round trip in seconds from an echoed ping, folded into the running estimate.
fn fold_rtt(rtt: Option<f32>, epoch: Instant, ms: u64) -> Option<f32> {
    let sample = ms_since(epoch).saturating_sub(ms) as f32 / 1000.0;
    if sample > TIMEOUT {
        return rtt;
    }
    Some(match rtt {
        None => sample,
        Some(r) => r + (sample - r) * 0.25,
    })
}

struct Peer {
    info: Option<PlayerInfo>,
    tx: Sender<String>,
    rx: Receiver<Wire>,
    alive: bool,
    joined: Instant,
    heard: Instant,
    pinged: Instant,
    rtt: Option<f32>,
}

impl Peer {
    /// Half the round trip: how late this peer's messages arrive.
    fn one_way(&self) -> f32 {
        (self.rtt.unwrap_or(0.0) * 0.5).min(MAX_ONE_WAY)
    }
}

pub struct Host {
    pub me: PlayerInfo,
    peers: Vec<Peer>,
    new_peers: Receiver<(Sender<String>, Receiver<Wire>)>,
    next_id: u8,
    pub map: usize,
    pub laps: usize,
    pub opts: NetOptions,
    pub racing: bool,
    referee: Option<Referee>,
    race_start: Instant,
    epoch: Instant,
    /// tells the listening thread to let the port go
    stop: Arc<AtomicBool>,
    /// answers the LAN search (None when another host on this computer has the port)
    beacon: Option<UdpSocket>,
    port: u16,
}

pub struct Client {
    pub id: Option<u8>,
    tx: Sender<String>,
    rx: Receiver<Wire>,
    closed: bool,
    open: bool,
    epoch: Instant,
    heard: Instant,
    pinged: Instant,
    /// round trip to the host (seconds), once a pong came back
    pub rtt: Option<f32>,
}

pub enum Net {
    Host(Host),
    Client(Client),
}

impl Host {
    /// Listens on all interfaces; fails when the port is taken.
    pub fn start(me: PlayerInfo, map: usize, laps: usize, port: u16) -> Result<Host, String> {
        let listener = TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("port {port} : {e}"))?;
        listener.set_nonblocking(true).map_err(|e| format!("port {port} : {e}"))?;
        let (peer_tx, new_peers) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        thread::spawn(move || {
            // the listener is dropped (the port freed) when the host is
            while !stopped.load(Ordering::Relaxed) {
                let stream = match listener.accept() {
                    Ok((s, _)) => s,
                    Err(_) => {
                        thread::sleep(Duration::from_millis(20));
                        continue;
                    }
                };
                let peer_tx = peer_tx.clone();
                thread::spawn(move || {
                    // on Windows an accepted socket inherits non-blocking mode
                    let _ = stream.set_nonblocking(false);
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
        let now = Instant::now();
        let beacon = UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)).ok().filter(|b| b.set_nonblocking(true).is_ok());
        Ok(Host {
            me: PlayerInfo { id: 0, ..me },
            peers: Vec::new(),
            new_peers,
            next_id: 1,
            map,
            laps,
            opts: NetOptions::default(),
            racing: false,
            referee: None,
            race_start: now,
            epoch: now,
            stop,
            beacon,
            port,
        })
    }

    /// Players that have not been heard from for a while: (id, seconds).
    pub fn silent(&self) -> Vec<(u8, f32)> {
        let now = Instant::now();
        self.peers
            .iter()
            .filter(|p| p.alive)
            .filter_map(|p| {
                let quiet = now.duration_since(p.heard).as_secs_f32();
                p.info.as_ref().filter(|_| quiet > SILENT_AFTER).map(|i| (i.id, quiet))
            })
            .collect()
    }

    /// Sends a player away (the host chose to go on without them).
    pub fn kick(&mut self, id: u8) -> Vec<NetEvent> {
        let mut events = Vec::new();
        if let Some(k) = self.peers.iter().position(|p| p.alive && p.info.as_ref().is_some_and(|i| i.id == id)) {
            let _ = self.peers[k].tx.send(encode(&Msg::Reject { reason: "ne répondait plus".into() }));
            self.drop_peer(k, &mut events);
        }
        events
    }

    /// Answers the "who is there?" of players looking for a game.
    fn answer_search(&self) {
        let Some(b) = &self.beacon else { return };
        let mut buf = [0u8; 512];
        while let Ok((len, from)) = b.recv_from(&mut buf) {
            let Ok(Beacon::Find { version }) = serde_json::from_slice::<Beacon>(&buf[..len]) else { continue };
            let game = Beacon::Game { name: self.me.name.clone(), port: self.port, players: self.players().len(), map: self.map, racing: self.racing, version: VERSION };
            let _ = version;
            if let Ok(text) = serde_json::to_vec(&game) {
                let _ = b.send_to(&text, from);
            }
        }
    }

    pub fn players(&self) -> Vec<PlayerInfo> {
        let mut list = vec![self.me.clone()];
        list.extend(self.peers.iter().filter(|p| p.alive).filter_map(|p| p.info.clone()));
        list
    }

    /// Round trip to a player (seconds), once known.
    pub fn peer_rtt(&self, id: u8) -> Option<f32> {
        self.peers.iter().find(|p| p.alive && p.info.as_ref().is_some_and(|i| i.id == id)).and_then(|p| p.rtt)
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
        self.broadcast(&Msg::Lobby { players: self.players(), map: self.map, laps: self.laps, opts: self.opts }, None);
    }

    pub fn start_race(&mut self) {
        self.racing = true;
        let players = self.players();
        self.referee = Some(Referee::new(self.map, self.opts.layout, self.laps, &players));
        self.race_start = Instant::now();
        self.broadcast(&Msg::Start { players, map: self.map, laps: self.laps, opts: self.opts }, None);
    }

    /// Back to the lobby after a race: new players may join again.
    pub fn end_race(&mut self) {
        self.racing = false;
        self.referee = None;
        self.send_lobby();
    }

    /// A peer is gone: everybody hears about it.
    fn drop_peer(&mut self, k: usize, events: &mut Vec<NetEvent>) -> bool {
        if !self.peers[k].alive {
            return false;
        }
        self.peers[k].alive = false;
        let Some(info) = self.peers[k].info.clone() else { return false };
        self.broadcast(&Msg::Bye { id: info.id }, None);
        events.push(NetEvent::Left(info.id));
        true
    }

    pub fn poll(&mut self) -> Vec<NetEvent> {
        let mut events = Vec::new();
        let now = Instant::now();
        self.answer_search();
        while let Ok((tx, rx)) = self.new_peers.try_recv() {
            self.peers.push(Peer { info: None, tx, rx, alive: true, joined: now, heard: now, pinged: now, rtt: None });
        }
        let mut lobby_changed = false;
        for k in 0..self.peers.len() {
            loop {
                let wire = match self.peers[k].rx.try_recv() {
                    Ok(w) => w,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => Wire::Closed,
                };
                let msg = match wire {
                    Wire::Msg(m) => m,
                    Wire::Open => continue,
                    Wire::Closed | Wire::Failed(_) => {
                        lobby_changed |= self.drop_peer(k, &mut events);
                        break;
                    }
                };
                self.peers[k].heard = now;
                match msg {
                    Msg::Ping { ms } => {
                        let _ = self.peers[k].tx.send(encode(&Msg::Pong { ms }));
                    }
                    Msg::Pong { ms } => self.peers[k].rtt = fold_rtt(self.peers[k].rtt, self.epoch, ms),
                    Msg::Hello { name, car, color, livery, version } if self.peers[k].info.is_none() => {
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
                        self.peers[k].info = Some(PlayerInfo { id, name, car: car.min(CAR_COUNT - 1), color: color % crate::cars::PAINTS.len(), livery: livery.sanitized() });
                        let _ = self.peers[k].tx.send(encode(&Msg::Welcome { id }));
                        // a first ping right away: the round trip is known before the start
                        let _ = self.peers[k].tx.send(encode(&Msg::Ping { ms: ms_since(self.epoch) }));
                        self.peers[k].pinged = now;
                        events.push(NetEvent::Joined(id));
                        lobby_changed = true;
                    }
                    Msg::State { x, z, h, vx, vz, yaw, steer, cp, brake, slide, ts, .. } => {
                        // a client may only speak for itself
                        let Some(id) = self.peers[k].info.as_ref().map(|i| i.id) else { continue };
                        // the host's clock when the car was there: its message took about half a round trip
                        let clock = self.race_start.elapsed().as_secs_f32() - COUNTDOWN - self.peers[k].one_way();
                        let verdict = match &mut self.referee {
                            Some(r) => r.observe(id, macroquad::math::vec2(x, z), clock),
                            None => Verdict::Accept { progress: cp },
                        };
                        let progress = match verdict {
                            Verdict::Accept { progress } | Verdict::Finished { progress, .. } => progress,
                            Verdict::Drop => continue,
                            Verdict::Kick => {
                                let _ = self.peers[k].tx.send(encode(&Msg::Reject { reason: "positions incohérentes".into() }));
                                lobby_changed |= self.drop_peer(k, &mut events);
                                break;
                            }
                        };
                        let m = Msg::State { id, x, z, h, vx, vz, yaw, steer, cp: progress, brake, slide, ts };
                        self.broadcast(&m, Some(id));
                        events.push(NetEvent::State(m));
                        if let Verdict::Finished { time, .. } = verdict {
                            // the official time goes to everybody, the finisher included
                            self.broadcast(&Msg::Finish { id, time }, None);
                            events.push(NetEvent::Finish { id, time });
                        }
                    }
                    // finish times come from the referee, never from the clients
                    Msg::Finish { .. } => {}
                    _ => {}
                }
            }
            if !self.peers[k].alive {
                continue;
            }
            let p = &self.peers[k];
            if p.info.is_none() && now.duration_since(p.joined).as_secs_f32() > HELLO_TIMEOUT {
                // connected but never said who it is
                self.peers[k].alive = false;
            } else if now.duration_since(p.heard).as_secs_f32() > TIMEOUT {
                lobby_changed |= self.drop_peer(k, &mut events);
            } else if p.info.is_some() && now.duration_since(p.pinged).as_secs_f32() >= PING_EVERY {
                let _ = p.tx.send(encode(&Msg::Ping { ms: ms_since(self.epoch) }));
                self.peers[k].pinged = now;
            }
        }
        self.peers.retain(|p| p.alive);
        if lobby_changed && !self.racing {
            self.send_lobby();
        }
        if lobby_changed {
            events.push(NetEvent::Lobby { players: self.players(), map: self.map, laps: self.laps, opts: self.opts });
        }
        events
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Resolves, connects and shakes hands: the slow part of joining, run off the game thread.
fn open_socket(addr: &str) -> Result<WebSocket<TcpStream>, String> {
    let with_port = if addr.contains(':') { addr.to_string() } else { format!("{addr}:{PORT}") };
    let target: SocketAddr = with_port
        .to_socket_addrs()
        .map_err(|e| format!("adresse invalide : {e}"))?
        .next()
        .ok_or("adresse invalide")?;
    let stream = TcpStream::connect_timeout(&target, Duration::from_secs(3)).map_err(|e| e.to_string())?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let (ws, _) = tungstenite::client(format!("ws://{with_port}/"), stream).map_err(|e| format!("poignée de main refusée : {e}"))?;
    Ok(ws)
}

impl Client {
    /// Starts joining `addr` ("192.168.1.20" or "host:port") without waiting:
    /// poll() reports Joined, or Disconnected with the reason.
    pub fn connect(addr: &str, name: &str, car: usize, color: usize, livery: Livery) -> Client {
        let (out_tx, out_rx) = channel();
        let (in_tx, in_rx) = channel();
        let addr = addr.trim().to_string();
        // queued now, sent as soon as the socket is up
        let _ = out_tx.send(encode(&Msg::Hello { name: name.to_string(), car, color, livery, version: VERSION }));
        thread::spawn(move || match open_socket(&addr) {
            Ok(ws) => {
                let _ = in_tx.send(Wire::Open);
                pump(ws, out_rx, in_tx);
            }
            Err(e) => {
                let _ = in_tx.send(Wire::Failed(e));
            }
        });
        let now = Instant::now();
        Client { id: None, tx: out_tx, rx: in_rx, closed: false, open: false, epoch: now, heard: now, pinged: now, rtt: None }
    }

    /// Half the round trip to the host (seconds): how late the host's messages arrive.
    pub fn one_way(&self) -> f32 {
        (self.rtt.unwrap_or(0.0) * 0.5).min(MAX_ONE_WAY)
    }

    fn send(&self, m: &Msg) {
        let _ = self.tx.send(encode(m));
    }

    pub fn poll(&mut self) -> Vec<NetEvent> {
        let mut events = Vec::new();
        if self.closed {
            return events;
        }
        let now = Instant::now();
        loop {
            let wire = match self.rx.try_recv() {
                Ok(w) => w,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => Wire::Closed,
            };
            let msg = match wire {
                Wire::Open => {
                    self.open = true;
                    self.heard = now;
                    // a first ping right away
                    self.send(&Msg::Ping { ms: ms_since(self.epoch) });
                    self.pinged = now;
                    continue;
                }
                Wire::Failed(e) => {
                    self.closed = true;
                    events.push(NetEvent::Disconnected(format!("Connexion impossible : {e}")));
                    return events;
                }
                Wire::Closed => {
                    self.closed = true;
                    events.push(NetEvent::Disconnected("Déconnecté : l'hôte a fermé la partie".into()));
                    return events;
                }
                Wire::Msg(m) => m,
            };
            self.heard = now;
            match msg {
                Msg::Ping { ms } => self.send(&Msg::Pong { ms }),
                Msg::Pong { ms } => self.rtt = fold_rtt(self.rtt, self.epoch, ms),
                Msg::Welcome { id } => {
                    self.id = Some(id);
                    events.push(NetEvent::Joined(id));
                }
                Msg::Reject { reason } => {
                    self.closed = true;
                    events.push(NetEvent::Rejected(reason));
                    return events;
                }
                Msg::Lobby { players, map, laps, opts } => events.push(NetEvent::Lobby { players, map: map.min(crate::maps::MAP_COUNT - 1), laps, opts }),
                Msg::Start { players, map, laps, opts } => events.push(NetEvent::Start { players, map: map.min(crate::maps::MAP_COUNT - 1), laps, opts }),
                m @ Msg::State { .. } => events.push(NetEvent::State(m)),
                Msg::Finish { id, time } => events.push(NetEvent::Finish { id, time }),
                Msg::Bye { id } => events.push(NetEvent::Left(id)),
                Msg::Hello { .. } => {}
            }
        }
        if self.open {
            if now.duration_since(self.heard).as_secs_f32() > TIMEOUT {
                self.closed = true;
                events.push(NetEvent::Disconnected(format!("Déconnecté : plus de nouvelles de l'hôte depuis {TIMEOUT:.0} s")));
            } else if now.duration_since(self.pinged).as_secs_f32() >= PING_EVERY {
                self.send(&Msg::Ping { ms: ms_since(self.epoch) });
                self.pinged = now;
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
            Net::Client(c) => c.send(m),
        }
    }
}

/// The LAN search, over UDP (JSON tagged by "t" like the game messages).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Beacon {
    /// a player looking for games
    Find { version: u32 },
    /// a host's answer
    Game { name: String, port: u16, players: usize, map: usize, racing: bool, version: u32 },
}

/// A game found on the local network.
#[derive(Clone, Debug, PartialEq)]
pub struct LanGame {
    /// address to join ("192.168.1.20:47820")
    pub addr: String,
    pub name: String,
    pub players: usize,
    pub map: usize,
    pub racing: bool,
    pub version: u32,
    seen: Instant,
}

/// Looks for games on the local network: asks every second, keeps the answers
/// heard in the last 4 seconds.
pub struct Finder {
    sock: Option<UdpSocket>,
    asked: Option<Instant>,
    pub games: Vec<LanGame>,
    /// where to ask: the broadcast address, and this computer
    targets: Vec<SocketAddr>,
}

impl Finder {
    pub fn new() -> Finder {
        let sock = UdpSocket::bind("0.0.0.0:0").ok().filter(|s| s.set_broadcast(true).is_ok() && s.set_nonblocking(true).is_ok());
        let targets = [format!("255.255.255.255:{DISCOVERY_PORT}"), format!("127.0.0.1:{DISCOVERY_PORT}")].iter().filter_map(|a| a.parse().ok()).collect();
        Finder { sock, asked: None, games: Vec::new(), targets }
    }

    pub fn poll(&mut self) {
        let Some(sock) = &self.sock else { return };
        let now = Instant::now();
        if self.asked.is_none_or(|t| now.duration_since(t).as_secs_f32() >= 1.0) {
            self.asked = Some(now);
            if let Ok(text) = serde_json::to_vec(&Beacon::Find { version: VERSION }) {
                for t in &self.targets {
                    let _ = sock.send_to(&text, t);
                }
            }
        }
        let mut buf = [0u8; 512];
        while let Ok((len, from)) = sock.recv_from(&mut buf) {
            let Ok(Beacon::Game { name, port, players, map, racing, version }) = serde_json::from_slice::<Beacon>(&buf[..len]) else { continue };
            let addr = format!("{}:{port}", from.ip());
            let game = LanGame { addr: addr.clone(), name: crate::profile::clean_name(&name), players, map: map.min(crate::maps::MAP_COUNT - 1), racing, version, seen: now };
            match self.games.iter_mut().find(|g| g.addr == addr) {
                Some(g) => *g = game,
                None => self.games.push(game),
            }
        }
        // the same game may answer on loopback and on the LAN address: keep one
        self.games.retain(|g| now.duration_since(g.seen).as_secs_f32() < 4.0);
        let mut seen = std::collections::HashSet::new();
        self.games.retain(|g| seen.insert((g.name.clone(), g.addr.rsplit(':').next().unwrap_or("").to_string(), g.players)));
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
    pub(crate) fn grid_spot(map: usize, layout: Layout, slot: usize) -> macroquad::math::Vec2 {
        let m = &crate::maps::maps()[map];
        let track = crate::track::Track::for_map(m, layout);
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
        let m = Msg::State { id: 2, x: 1.5, z: -3.0, h: 0.5, vx: 0.0, vz: 10.0, yaw: 0.1, steer: -0.2, cp: 1.25, brake: true, slide: 0.0, ts: 0.0 };
        let text = encode(&m);
        assert!(text.starts_with(r#"{"t":"state","id":2,"x":1.5"#), "{text}");
        assert!(text.ends_with(r#","slide":0.0,"ts":0.0}"#), "{text}");
        // "ts" may be missing: it reads as 0
        let old: Msg = serde_json::from_str(r#"{"t":"state","id":2,"x":1.5,"z":-3,"h":0.5,"vx":0,"vz":10,"yaw":0.1,"steer":-0.2,"cp":1.25,"brake":true,"slide":0}"#).unwrap();
        assert_eq!(old, m);
        assert_eq!(encode(&Msg::Ping { ms: 1234 }), r#"{"t":"ping","ms":1234}"#);
        let hello: Msg = serde_json::from_str(r#"{"name":"Ana","t":"hello","car":1,"color":4,"version":1}"#).unwrap();
        assert_eq!(hello, Msg::Hello { name: "Ana".into(), car: 1, color: 4, livery: Livery::default(), version: 1 });
        // race options: the layout in full, missing fields get their defaults
        let opts = NetOptions { layout: Layout { reverse: true, width: -1, alt: false }, weather: 3, collisions: false };
        let start = encode(&Msg::Start { players: vec![], map: 2, laps: 4, opts });
        assert_eq!(start, r#"{"t":"start","players":[],"map":2,"laps":4,"opts":{"layout":{"reverse":true,"width":-1,"alt":false},"weather":3,"collisions":false}}"#);
        let lobby: Msg = serde_json::from_str(r#"{"t":"lobby","players":[],"map":1,"laps":3,"opts":{"weather":2}}"#).unwrap();
        assert_eq!(lobby, Msg::Lobby { players: vec![], map: 1, laps: 3, opts: NetOptions { weather: 2, ..Default::default() } });
        let find = serde_json::to_string(&Beacon::Find { version: VERSION }).unwrap();
        assert_eq!(find, format!(r#"{{"t":"find","version":{VERSION}}}"#));
    }

    /// A host and two clients on this computer: join, lobby, start, states relayed.
    #[test]
    fn host_and_clients_talk_over_loopback() {
        let port = 47900;
        let me = PlayerInfo { id: 0, name: "Hôte".into(), car: 0, color: 0, livery: Livery::default() };
        let mut host = Net::Host(Host::start(me, 1, 3, port).unwrap());
        let addr = format!("127.0.0.1:{port}");
        let mut a = Net::Client(Client::connect(&addr, "Alice", 1, 2, Livery { design: 4, rims: 3, lights: 2, ..Default::default() }));
        assert_eq!(wait_for(&mut host, &mut a, |e| matches!(e, NetEvent::Joined(_))), Some(NetEvent::Joined(1)));
        let mut b = Net::Client(Client::connect(&addr, "Bob", 2, 5, Livery::default()));
        assert_eq!(wait_for(&mut host, &mut b, |e| matches!(e, NetEvent::Joined(_))), Some(NetEvent::Joined(2)));
        let lobby = wait_for(&mut host, &mut a, |e| matches!(e, NetEvent::Lobby { players, .. } if players.len() == 3)).expect("lobby");
        if let NetEvent::Lobby { players, map, laps, .. } = lobby {
            assert_eq!((map, laps), (1, 3));
            assert_eq!(players[2].name, "Bob");
            // each player's livery reaches the others
            assert_eq!((players[1].livery.design, players[1].livery.rims, players[1].livery.lights), (4, 3, 2));
        }
        if let Net::Host(h) = &mut host {
            h.start_race();
        }
        assert!(wait_for(&mut host, &mut b, |e| matches!(e, NetEvent::Start { .. })).is_some());

        // a state far from Bob's grid box is dropped; one on it goes through the
        // host to Alice, with Bob's id forced and the host's own progress
        let grid = grid_spot(1, Layout::default(), 2);
        b.send(&Msg::State { id: 9, x: grid.x + 300.0, z: grid.y, h: 0.0, vx: 0.0, vz: 0.0, yaw: 0.0, steer: 0.0, cp: 2.9, brake: false, slide: 0.0, ts: 0.0 });
        b.send(&Msg::State { id: 9, x: grid.x, z: grid.y, h: 0.0, vx: 0.0, vz: 0.0, yaw: 0.0, steer: 0.0, cp: 2.9, brake: false, slide: 0.0, ts: 0.0 });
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
        let mut late = Net::Client(Client::connect(&addr, "Tard", 0, 0, Livery::default()));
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

        // pings went both ways: each side knows the round trip
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_millis(1500) {
            let _ = host.poll();
            let _ = a.poll();
            thread::sleep(Duration::from_millis(5));
        }
        let Net::Client(ca) = &a else { unreachable!() };
        let rtt = ca.rtt.expect("client round trip");
        assert!((0.0..0.2).contains(&rtt), "{rtt}");
        let Net::Host(h) = &host else { unreachable!() };
        assert!(h.peer_rtt(1).is_some_and(|r| r < 0.2), "host round trip");

        // the host answers the LAN search
        let mut finder = Finder::new();
        let t0 = Instant::now();
        while finder.games.is_empty() && t0.elapsed() < Duration::from_secs(3) {
            let _ = host.poll();
            finder.poll();
            thread::sleep(Duration::from_millis(20));
        }
        assert!(finder.games.iter().any(|g| g.name == "Hôte" && g.addr.ends_with(&format!(":{port}")) && g.racing), "{:?}", finder.games);

        // closing the host frees the port at once
        drop(host);
        drop(a);
        thread::sleep(Duration::from_millis(100));
        let me = PlayerInfo { id: 0, name: "Hôte".into(), car: 0, color: 0, livery: Livery::default() };
        assert!(Host::start(me, 1, 3, port).is_ok(), "port still taken");
    }

    /// A wrong address is reported by poll, without blocking the game.
    #[test]
    fn failed_join_is_reported() {
        let t0 = Instant::now();
        let mut c = Client::connect("127.0.0.1:1", "Ana", 0, 0, Livery::default());
        assert!(t0.elapsed() < Duration::from_millis(100), "connect blocked");
        let mut why = None;
        while why.is_none() && t0.elapsed() < Duration::from_secs(5) {
            why = c.poll().into_iter().find_map(|e| if let NetEvent::Disconnected(w) = e { Some(w) } else { None });
            thread::sleep(Duration::from_millis(10));
        }
        let why = why.expect("no failure reported");
        assert!(why.starts_with("Connexion impossible"), "{why}");
    }

    /// Network check against another running build (run by hand):
    ///   TORQUE_PROBE=host:47910 cargo test --release probe -- --ignored --nocapture
    ///   TORQUE_PROBE=join:127.0.0.1:47910 ...
    /// The other side runs the same test with the other role.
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
        let me = PlayerInfo { id: 0, name: "Rust".into(), car: 0, color: 0, livery: Livery::default() };
        let mut host = Net::Host(Host::start(me, 2, 1, port).unwrap());
        // a reversed, wide layout in the rain: the grid boxes must agree on both sides
        if let Net::Host(h) = &mut host {
            h.opts = probe_options();
        }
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
                    NetEvent::State(Msg::State { x, cp, .. }) if x == grid_spot(2, probe_options().layout, 1).x && cp < 0.0 => got_state = true,
                    // the client's own finish is never accepted
                    NetEvent::Finish { .. } => got_finish = true,
                    _ => {}
                }
            }
            if started {
                host.send(&Msg::State { id: 0, x: 1.5, z: -2.0, h: 0.25, vx: 3.0, vz: 4.0, yaw: 0.0, steer: 0.0, cp: 0.5, brake: false, slide: 0.0, ts: 0.0 });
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

    /// The options both probes use.
    fn probe_options() -> NetOptions {
        NetOptions { layout: Layout { reverse: true, width: 1, alt: true }, weather: 2, collisions: true }
    }

    fn probe_join(addr: &str) -> bool {
        let mut net = Net::Client(Client::connect(addr, "Rust", 1, 3, Livery::default()));
        let t0 = Instant::now();
        let (mut racing, mut got_state) = (false, false);
        while t0.elapsed() < Duration::from_secs(20) && !got_state {
            for e in net.poll() {
                println!("join <- {e:?}");
                match e {
                    NetEvent::Start { players, map, laps, opts } => racing = players.len() == 2 && map == 2 && laps == 1 && opts == probe_options(),
                    NetEvent::State(Msg::State { id: 0, x, .. }) if x == 1.5 => got_state = true,
                    _ => {}
                }
            }
            if racing {
                let id = net.my_id().unwrap_or(0);
                // slot 1 of map 2: where the host expects this car before the start
                let grid = grid_spot(2, probe_options().layout, 1);
                net.send(&Msg::State { id, x: grid.x, z: grid.y, h: 0.0, vx: 0.0, vz: 0.0, yaw: 0.0, steer: 0.0, cp: 0.25, brake: true, slide: 0.0, ts: 0.0 });
                net.send(&Msg::Finish { id, time: 12.5 });
            }
            thread::sleep(Duration::from_millis(50));
        }
        thread::sleep(Duration::from_millis(300));
        got_state
    }
}
