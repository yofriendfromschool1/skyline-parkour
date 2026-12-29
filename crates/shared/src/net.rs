//! Engine-free UDP client. The game, the bots and the integration tests all use
//! this same code to talk to a server.

use crate::GameMode;
use crate::climate::{Choice, Climate};
use crate::movement::DoorAct;
use crate::protocol::*;
use crate::rng::Rng;
use glam::Vec3;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(8);
const HELLO_EVERY: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Connecting,
    Connected,
    Rejected,
    Lost,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NetEvent {
    Connected { id: PlayerId, seed: u64, mode: GameMode, color: u8 },
    Rejected(String),
    Lost,
    Joined { id: PlayerId, name: String, color: u8 },
    Left { id: PlayerId, name: String },
    State { id: PlayerId, time: f64, state: PlayerState },
    Chat { from: PlayerId, name: String, text: String },
    Notice(String),
    Board { course: u8, geared: bool, top: Vec<BoardEntry> },
    Race(RaceState),
    /// Somebody else's spring pads, all of them.
    Springs { owner: PlayerId, at: Vec<Vec3> },
    /// Somebody else's cables, all of them.
    Lines { owner: PlayerId, at: Vec<(Vec3, Vec3)> },
    /// A door is not as we have it: what became of it, and how many seconds ago.
    Door { index: usize, act: DoorAct, ago: f32 },
    /// Hour and weather of the room.
    Climate(Climate),
    /// Tag, Hide & Seek, or Ranked match broadcast.
    Mode(crate::modes::ModeSnapshot),
    /// Competitive rank tier badge update for a player.
    Rank { id: PlayerId, tier: u8 },
}

/// Artificial bad weather, for tests and `--lag`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Weather {
    /// One-way delay added in each direction.
    pub delay: Duration,
    pub jitter: Duration,
    pub loss: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub rtt_ms: f32,
    pub sent: u64,
    pub received: u64,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub last_tick: u32,
    /// Smoothed share of server ticks that never arrived.
    pub loss: f32,
}

pub struct NetClient {
    socket: UdpSocket,
    server: SocketAddr,
    name: String,
    status: Status,
    token: u32,
    pub id: PlayerId,
    pub players: HashMap<PlayerId, (String, u8)>,
    pub stats: Stats,
    channel: Reliable<ClientEvent, ServerEvent>,
    started: Instant,
    last_heard: Instant,
    last_hello: Option<Instant>,
    /// What to add to our own clock for that of the world, once anything is known.
    world: Option<f64>,
    weather: Weather,
    rng: Rng,
    /// Packets held back by `weather`: due time, outgoing?, data.
    held: Vec<(Instant, bool, Vec<u8>)>,
    /// Doors we did something with that the server has not confirmed: how often, and what
    /// was the last of it.
    doors: HashMap<u16, (u32, DoorAct)>,
}

impl NetClient {
    pub fn connect(server: impl ToSocketAddrs, name: &str) -> std::io::Result<Self> {
        // Prefer IPv4: servers bind 0.0.0.0 by default and "localhost" often
        // resolves to ::1 first.
        let addrs: Vec<SocketAddr> = server.to_socket_addrs()?.collect();
        let server = addrs
            .iter()
            .find(|a| a.is_ipv4())
            .or(addrs.first())
            .copied()
            .ok_or_else(|| std::io::Error::new(ErrorKind::NotFound, "address did not resolve"))?;
        let socket = UdpSocket::bind(if server.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" })?;
        socket.set_nonblocking(true)?;
        let now = Instant::now();
        Ok(Self {
            socket,
            server,
            name: clean(name, MAX_NAME),
            status: Status::Connecting,
            token: 0,
            id: 0,
            players: HashMap::new(),
            stats: Stats::default(),
            channel: Reliable::default(),
            started: now,
            last_heard: now,
            last_hello: None,
            world: None,
            weather: Weather::default(),
            rng: Rng::new(now.elapsed().as_nanos() as u64 ^ server.port() as u64),
            held: Vec::new(),
            doors: HashMap::new(),
        })
    }

    pub fn with_weather(mut self, w: Weather) -> Self {
        self.weather = w;
        self
    }

    pub fn status(&self) -> Status {
        self.status
    }

    pub fn server(&self) -> SocketAddr {
        self.server
    }

    /// Milliseconds on this client's clock.
    pub fn clock_ms(&self) -> u32 {
        self.started.elapsed().as_millis() as u32
    }

    /// Seconds on the clock of the world, as the server has it now.
    pub fn world_clock(&self) -> f64 {
        self.started.elapsed().as_secs_f64() + self.world.unwrap_or(0.0)
    }

    /// The server's clock said `ms` when it sent this; since then it was half a round trip
    /// on its way.
    fn hear_clock(&mut self, ms: u32) {
        let now = ms as f64 / 1000.0 + self.stats.rtt_ms as f64 / 2000.0;
        let said = now - self.started.elapsed().as_secs_f64();
        self.world = Some(match self.world {
            // Bit by bit, so that a late packet moves no car.
            Some(w) if (said - w).abs() < 0.25 => w + (said - w) * 0.04,
            _ => said,
        });
    }

    /// Another hour or another weather, for everybody here.
    pub fn climate(&mut self, choice: Choice) {
        self.channel.push(ClientEvent::Climate(choice));
    }

    pub fn chat(&mut self, text: &str) {
        let text = clean(text, MAX_CHAT);
        if !text.is_empty() {
            self.channel.push(ClientEvent::Chat(text));
        }
    }

    pub fn race(&mut self, ask: RaceAsk) {
        self.channel.push(ClientEvent::Race(ask));
    }

    pub fn mode(&mut self, ask: crate::modes::ModeAsk) {
        self.channel.push(ClientEvent::Mode(ask));
    }

    pub fn finish(&mut self, course: u8, geared: bool, ms: u32) {
        self.channel.push(ClientEvent::Finish { course, geared, ms });
    }

    /// Tell everyone where our spring pads are.
    pub fn lines(&mut self, at: &[crate::world::Zipline]) {
        self.channel.push(ClientEvent::Lines(at.iter().map(|z| (z.a, z.b)).collect()));
    }

    pub fn door(&mut self, index: usize, act: DoorAct) {
        let index = index as u16;
        let d = self.doors.entry(index).or_insert((0, act));
        *d = (d.0 + 1, act);
        self.channel.push(ClientEvent::Door { index, act });
    }

    /// The server's word on a door. As long as something of our own is still on its way there,
    /// that is what the door will be, and whatever came before it would only make it flap.
    fn hear_door(&mut self, by: PlayerId, index: u16, act: DoorAct) -> bool {
        let Some((waiting, last)) = self.doors.get_mut(&index) else { return true };
        if by != self.id {
            return false;
        }
        *waiting -= 1;
        let (done, last) = (*waiting == 0, *last);
        if done {
            self.doors.remove(&index);
        }
        done && last != act
    }

    pub fn springs(&mut self, at: &[Vec3]) {
        self.channel.push(ClientEvent::Springs(at.to_vec()));
    }

    /// Send our state (or a keep-alive). Call at the desired send rate.
    pub fn send(&mut self, state: Option<PlayerState>) {
        self.send_at(state, self.clock_ms());
    }

    /// [`send`](Self::send) with an explicit clock, for simulations that do not
    /// run in real time.
    pub fn send_at(&mut self, state: Option<PlayerState>, time: u32) {
        match self.status {
            Status::Connected => {
                let p = ClientPacket::Play {
                    token: self.token,
                    time,
                    state: state.map(Into::into),
                    ack: self.channel.ack(),
                    events: self.channel.pending(500),
                };
                self.transmit(encode(&p));
            }
            Status::Connecting => {
                let now = Instant::now();
                if self.last_hello.is_none_or(|t| now - t > HELLO_EVERY) {
                    self.last_hello = Some(now);
                    self.transmit(encode(&ClientPacket::Hello { proto: PROTOCOL, name: self.name.clone() }));
                }
            }
            _ => {}
        }
    }

    fn transmit(&mut self, data: Vec<u8>) {
        self.stats.sent += 1;
        self.stats.bytes_out += data.len() as u64;
        if let Some(due) = self.forecast() {
            match due {
                Some(at) => self.held.push((at, true, data)),
                None => {
                    let _ = self.socket.send_to(&data, self.server);
                }
            }
        }
    }

    /// `None`: drop. `Some(None)`: deliver now. `Some(Some(t))`: deliver at `t`.
    fn forecast(&mut self) -> Option<Option<Instant>> {
        let w = self.weather;
        if w.loss > 0.0 && self.rng.chance(w.loss) {
            return None;
        }
        if w.delay.is_zero() && w.jitter.is_zero() {
            return Some(None);
        }
        Some(Some(Instant::now() + w.delay + w.jitter.mul_f32(self.rng.f())))
    }

    /// Receive everything waiting and return what happened.
    pub fn poll(&mut self) -> Vec<NetEvent> {
        let mut events = Vec::new();
        let mut buf = [0u8; 2048];
        loop {
            match self.socket.recv_from(&mut buf) {
                Ok((n, from)) if from == self.server => {
                    let data = buf[..n].to_vec();
                    match self.forecast() {
                        Some(Some(at)) => self.held.push((at, false, data)),
                        Some(None) => self.handle(&data, &mut events),
                        None => {}
                    }
                }
                Ok(_) => {}
                // Windows reports ICMP "port unreachable" here; the timeout below
                // decides whether the server is really gone.
                Err(e) if e.kind() == ErrorKind::ConnectionReset => {}
                Err(_) => break,
            }
        }
        if !self.held.is_empty() {
            let now = Instant::now();
            let (due, wait): (Vec<_>, Vec<_>) = std::mem::take(&mut self.held).into_iter().partition(|h| h.0 <= now);
            self.held = wait;
            for (_, outgoing, data) in due {
                if outgoing {
                    let _ = self.socket.send_to(&data, self.server);
                } else {
                    self.handle(&data, &mut events);
                }
            }
        }
        if matches!(self.status, Status::Connected | Status::Connecting) && self.last_heard.elapsed() > TIMEOUT {
            self.status = Status::Lost;
            events.push(NetEvent::Lost);
        }
        events
    }

    fn handle(&mut self, data: &[u8], events: &mut Vec<NetEvent>) {
        let Some(packet) = decode::<ServerPacket>(data) else { return };
        self.last_heard = Instant::now();
        self.stats.received += 1;
        self.stats.bytes_in += data.len() as u64;
        match packet {
            ServerPacket::Welcome { id, token, seed, mode, color, clock, .. } => {
                if self.status == Status::Connecting {
                    self.hear_clock(clock);
                    self.status = Status::Connected;
                    self.id = id;
                    self.token = token;
                    events.push(NetEvent::Connected { id, seed, mode, color });
                }
            }
            ServerPacket::Reject(why) => {
                if self.status == Status::Connecting {
                    self.status = Status::Rejected;
                    events.push(NetEvent::Rejected(why));
                }
            }
            ServerPacket::Snapshot { tick, clock, echo, held, ack, events: incoming, players } => {
                if self.status != Status::Connected {
                    return;
                }
                if tick > self.stats.last_tick {
                    let missed = (tick - self.stats.last_tick - 1).min(30) as f32;
                    if self.stats.last_tick > 0 {
                        self.stats.loss += (missed / (missed + 1.0) - self.stats.loss) * 0.02;
                    }
                    self.stats.last_tick = tick;
                }
                if echo > 0 {
                    let rtt = self.clock_ms().saturating_sub(echo).saturating_sub(held as u32) as f32;
                    let k = if self.stats.rtt_ms == 0.0 { 1.0 } else { 0.08 };
                    self.stats.rtt_ms += (rtt - self.stats.rtt_ms) * k;
                }
                self.hear_clock(clock);
                self.channel.acked(ack);
                for ev in self.channel.accept(incoming) {
                    self.event(ev, events);
                }
                for e in players.into_iter().filter(|e| e.id != self.id) {
                    events.push(NetEvent::State { id: e.id, time: e.time as f64 / 1000.0, state: e.state.into() });
                }
            }
        }
    }

    fn event(&mut self, ev: ServerEvent, out: &mut Vec<NetEvent>) {
        let who = |s: &Self, id| s.players.get(&id).map_or_else(|| "?".into(), |p: &(String, u8)| p.0.clone());
        match ev {
            ServerEvent::Joined { id, name, color } => {
                self.players.insert(id, (name.clone(), color));
                out.push(NetEvent::Joined { id, name, color });
            }
            ServerEvent::Left { id } => {
                let name = who(self, id);
                self.players.remove(&id);
                out.push(NetEvent::Left { id, name });
            }
            ServerEvent::Chat { from, text } => out.push(NetEvent::Chat { from, name: who(self, from), text }),
            ServerEvent::Notice(t) => out.push(NetEvent::Notice(t)),
            ServerEvent::Board { course, geared, top } => out.push(NetEvent::Board { course, geared, top }),
            ServerEvent::Race(r) => out.push(NetEvent::Race(r)),
            ServerEvent::Springs { owner, at } => out.push(NetEvent::Springs { owner, at }),
            ServerEvent::Lines { owner, at } => out.push(NetEvent::Lines { owner, at }),
            ServerEvent::Door { by, index, act, ago } => {
                if self.hear_door(by, index, act) {
                    out.push(NetEvent::Door { index: index as usize, act, ago: ago as f32 / 1000.0 });
                }
            }
            ServerEvent::Climate(c) => out.push(NetEvent::Climate(c)),
            ServerEvent::Mode(m) => out.push(NetEvent::Mode(m)),
            ServerEvent::Rank { id, tier } => out.push(NetEvent::Rank { id, tier }),
        }
    }

    /// Say goodbye so others see us leave at once. Sent a few times in case one drops.
    pub fn leave(&mut self) {
        if self.status == Status::Connected {
            let bye = encode(&ClientPacket::Bye { token: self.token });
            for _ in 0..3 {
                let _ = self.socket.send_to(&bye, self.server);
            }
            self.status = Status::Lost;
        }
    }
}

impl Drop for NetClient {
    fn drop(&mut self) {
        self.leave();
    }
}
