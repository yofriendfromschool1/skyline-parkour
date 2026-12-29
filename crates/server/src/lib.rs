//! Skyline game server: one UDP socket, one thread, no engine.
//!
//! Movement is simulated by each client (that is what makes it feel instant), so
//! the server's job is to relay it fairly: check it is plausible, stamp it, send
//! compact snapshots, and own everything shared (names, chat, leaderboards).

mod races;

use races::Race;
use shared::GameMode;
use shared::city::{City, Kit};
use shared::climate::{Choice, Climate};
use shared::glam::Vec3;
use shared::loadout::{BackGear, Outfit};
use shared::movement::{DOOR_BACK, DoorAct};
use shared::protocol::*;
use shared::trials::{Run, TrialEvent};
use shared::world::{Door, DoorKind};
use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Config {
    pub seed: u64,
    pub mode: GameMode,
    /// Snapshots per second.
    pub hz: u32,
    pub max_players: usize,
    /// Where leaderboards are kept between restarts, if anywhere.
    pub board: Option<PathBuf>,
    /// Drop a player after this much silence.
    pub timeout: Duration,
    pub quiet: bool,
    /// Hour and weather to begin with, and seconds on the clock of the world.
    pub sky: Choice,
    pub clock: f64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            seed: shared::DEFAULT_SEED,
            mode: GameMode::Legacy,
            hz: 60,
            max_players: 32,
            board: None,
            timeout: Duration::from_secs(6),
            quiet: false,
            sky: Choice::default(),
            clock: 0.0,
        }
    }
}

/// Faster than any legal move, including pads and terminal falls.
const MAX_SPEED: f32 = 85.0;
/// The same for somebody whose uncapper is switched off its limit.
const MAX_UNCAPPED: f32 = 500.0;
/// Allowed gap between a claimed trial time and what the server measured.
const TRIAL_SLACK: f32 = 0.6;
const BOARD_SIZE: usize = 10;
const GEARED: &str = "+gear";
/// Doors in a row, and per second after that. More than fingers and feet can do.
const DOOR_BURST: f32 = 12.0;
const DOOR_RATE: f32 = 6.0;

struct Player {
    id: PlayerId,
    addr: SocketAddr,
    token: u32,
    name: String,
    color: u8,
    heard: Instant,
    /// Newest accepted state with the sender's clock.
    latest: Option<(u32, PlayerState)>,
    latest_at: Instant,
    channel: Reliable<ServerEvent, ClientEvent>,
    runs: Vec<Run>,
    /// When each current run started, by our clock.
    run_began: Vec<Instant>,
    /// Finishes measured here, waiting for the client's claim.
    measured: HashMap<(u8, bool), f32>,
    /// Whether gear was worn at any time during each current run.
    run_geared: Vec<bool>,
    chat_tokens: f32,
    /// How many more doors they may slam right now.
    door_tokens: f32,
    springs: Vec<Vec3>,
    lines: Vec<(Vec3, Vec3)>,
    rank_tier: u8,
}

enum ServerMode {
    Tag(shared::modes::TagMatch),
    HideSeek(shared::modes::HideSeekMatch),
    Lava(shared::modes::LavaMatch),
}

pub struct Server {
    socket: UdpSocket,
    cfg: Config,
    players: Vec<Player>,
    gates: Vec<Vec<Vec3>>,
    course_names: Vec<&'static str>,
    kits: Vec<Kit>,
    /// Without gear, and with.
    boards: Vec<[Vec<BoardEntry>; 2]>,
    races: Vec<Race>,
    /// Active Tag / Hide & Seek / Ranked Tag match, if any.
    mode_state: Option<ServerMode>,
    mode_tick_acc: f32,
    /// Every door of the city, and those that are not shut: what was done, and when.
    ways: Vec<Door>,
    doors: HashMap<u16, (DoorAct, Instant)>,
    next_id: PlayerId,
    tick: u32,
    began: Instant,
    climate: Climate,
}

impl Server {
    pub fn bind(addr: impl ToSocketAddrs, cfg: Config) -> std::io::Result<Self> {
        let socket = UdpSocket::bind(addr)?;
        socket.set_nonblocking(true)?;
        let city = City::generate_mode(cfg.seed, cfg.mode);
        let mut s = Self {
            socket,
            players: Vec::new(),
            gates: city.courses.iter().map(|c| c.gates.clone()).collect(),
            course_names: city.courses.iter().map(|c| c.name).collect(),
            kits: city.courses.iter().map(|c| c.kit).collect(),
            boards: vec![Default::default(); city.courses.len()],
            races: city.races.iter().enumerate().map(|(k, c)| Race::new(k as u8, c.gates.clone())).collect(),
            mode_state: None,
            mode_tick_acc: 0.0,
            ways: city.features.doors.clone(),
            doors: HashMap::new(),
            next_id: 1,
            tick: 0,
            began: Instant::now(),
            climate: Climate { now: cfg.sky.sane(), before: cfg.sky.sane(), ..Climate::default() },
            cfg,
        };
        s.load_board();
        Ok(s)
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.socket.local_addr().expect("bound socket has an address")
    }

    pub fn player_count(&self) -> usize {
        self.players.len()
    }

    /// Seconds on the clock of the world.
    fn clock(&self) -> f64 {
        self.cfg.clock + self.began.elapsed().as_secs_f64()
    }

    fn clock_ms(&self) -> u32 {
        (self.clock() * 1000.0) as u32
    }

    fn say(&self, text: impl std::fmt::Display) {
        if !self.cfg.quiet {
            println!("{text}");
        }
    }

    /// Serve until `stop` is set.
    pub fn run(&mut self, stop: &AtomicBool) {
        let step = Duration::from_secs_f64(1.0 / self.cfg.hz.clamp(10, 128) as f64);
        let mut next = Instant::now() + step;
        while !stop.load(Ordering::Relaxed) {
            self.receive();
            let now = Instant::now();
            if now >= next {
                self.broadcast();
                next += step;
                if now > next + step * 5 {
                    // Fell behind (sleep, debugger): do not try to catch up.
                    next = now + step;
                }
            }
            std::thread::sleep(next.saturating_duration_since(Instant::now()).min(Duration::from_millis(1)));
        }
        self.save_board();
    }

    fn receive(&mut self) {
        let mut buf = [0u8; 2048];
        // Bounded so a flood cannot starve the tick.
        for _ in 0..4096 {
            match self.socket.recv_from(&mut buf) {
                Ok((n, from)) => {
                    if let Some(p) = decode::<ClientPacket>(&buf[..n]) {
                        self.handle(from, p);
                    }
                }
                Err(e) if e.kind() == ErrorKind::ConnectionReset => {}
                Err(_) => break,
            }
        }
    }

    fn transmit(&self, to: SocketAddr, p: &ServerPacket) {
        let _ = self.socket.send_to(&encode(p), to);
    }

    fn handle(&mut self, from: SocketAddr, packet: ClientPacket) {
        match packet {
            ClientPacket::Hello { proto, name } => self.hello(from, proto, &name),
            ClientPacket::Bye { token } => {
                if let Some(i) = self.find(from, token) {
                    self.drop_player(i, "left");
                }
            }
            ClientPacket::Play { token, time, state, ack, events } => {
                let Some(i) = self.find(from, token) else { return };
                let p = &mut self.players[i];
                p.heard = Instant::now();
                p.channel.acked(ack);
                if let Some(s) = state {
                    self.accept_state(i, time, s.into());
                }
                let events = self.players[i].channel.accept(events);
                for e in events {
                    self.client_event(i, e);
                }
            }
        }
    }

    fn find(&mut self, from: SocketAddr, token: u32) -> Option<usize> {
        let i = self.players.iter().position(|p| p.token == token)?;
        // Same secret from a new address: a NAT moved the player's port.
        self.players[i].addr = from;
        Some(i)
    }

    fn hello(&mut self, from: SocketAddr, proto: u16, name: &str) {
        if proto != PROTOCOL {
            self.transmit(from, &ServerPacket::Reject(format!("version mismatch: server speaks {PROTOCOL}, you speak {proto}")));
            return;
        }
        // A repeated hello means our welcome got lost: send it again.
        let known = self.players.iter().find(|p| p.addr == from).map(|p| (p.id, p.token, p.color));
        let (id, token, color) = match known {
            Some(k) => k,
            None => {
                if self.players.len() >= self.cfg.max_players {
                    self.transmit(from, &ServerPacket::Reject("server is full".into()));
                    return;
                }
                self.join(from, name)
            }
        };
        self.transmit(from, &ServerPacket::Welcome { id, token, seed: self.cfg.seed, mode: self.cfg.mode, hz: self.cfg.hz as u8, color, clock: self.clock_ms() });
    }

    fn join(&mut self, addr: SocketAddr, name: &str) -> (PlayerId, u32, u8) {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let base = Some(clean(name, MAX_NAME)).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Runner{id}"));
        let taken = |n: &str| self.players.iter().any(|p| p.name == n);
        let mut name = base.clone();
        let mut k = 2;
        while taken(&name) {
            name = format!("{}{k}", base.chars().take(MAX_NAME - 2).collect::<String>());
            k += 1;
        }
        // First free accent colour, so small rooms never have twins.
        let color = (0..=u8::MAX).find(|c| self.players.iter().all(|p| p.color != *c)).unwrap_or(0);
        let mut channel = Reliable::default();
        channel.push(ServerEvent::Climate(self.climate));
        for p in &self.players {
            channel.push(ServerEvent::Joined { id: p.id, name: p.name.clone(), color: p.color });
            channel.push(ServerEvent::Rank { id: p.id, tier: p.rank_tier });
        }
        if let Some(ms) = &self.mode_state {
            let snap = match ms {
                ServerMode::Tag(t) => t.snapshot(0),
                ServerMode::HideSeek(h) => h.snapshot(),
                ServerMode::Lava(l) => l.snapshot(),
            };
            channel.push(ServerEvent::Mode(snap));
        }
        for (course, both) in self.boards.iter().enumerate() {
            for (k, top) in both.iter().enumerate().filter(|b| !b.1.is_empty()) {
                channel.push(ServerEvent::Board { course: course as u8, geared: k == 1, top: top.clone() });
            }
        }
        for r in self.races.iter().filter(|r| !r.state.racers.is_empty()) {
            channel.push(ServerEvent::Race(r.state.clone()));
        }
        // Doors that stand open, or lie on the floor.
        self.mend_doors();
        for (index, (act, at)) in &self.doors {
            channel.push(ServerEvent::Door { by: 0, index: *index, act: *act, ago: at.elapsed().as_millis().min(60_000) as u16 });
        }
        let now = Instant::now();
        let token = secret();
        self.say(format_args!("+ {name} (#{id}) from {addr}"));
        self.players.push(Player {
            id,
            addr,
            token,
            name: name.clone(),
            color,
            heard: now,
            latest: None,
            latest_at: now,
            channel,
            runs: vec![Run::default(); self.gates.len()],
            run_began: vec![now; self.gates.len()],
            measured: HashMap::new(),
            run_geared: vec![false; self.gates.len()],
            chat_tokens: 4.0,
            door_tokens: DOOR_BURST,
            springs: Vec::new(),
            lines: Vec::new(),
            rank_tier: 0,
        });
        // Pads that are already out.
        let out: Vec<ServerEvent> = self.players.iter().filter(|p| !p.springs.is_empty()).map(|p| ServerEvent::Springs { owner: p.id, at: p.springs.clone() }).chain(self.players.iter().filter(|p| !p.lines.is_empty()).map(|p| ServerEvent::Lines { owner: p.id, at: p.lines.clone() })).collect();
        if let Some(p) = self.players.last_mut() {
            out.into_iter().for_each(|e| p.channel.push(e));
        }
        // Everyone hears about it, the newcomer included (that is how they learn
        // the name they ended up with).
        self.announce(ServerEvent::Joined { id, name, color });
        (id, token, color)
    }

    fn announce(&mut self, ev: ServerEvent) {
        for p in &mut self.players {
            p.channel.push(ev.clone());
        }
    }

    fn drop_player(&mut self, i: usize, why: &str) {
        let p = self.players.remove(i);
        self.say(format_args!("- {} (#{}) {why}", p.name, p.id));
        self.announce(ServerEvent::Left { id: p.id });
        self.leave_races(p.id);
    }

    fn accept_state(&mut self, i: usize, time: u32, mut s: PlayerState) {
        let p = &mut self.players[i];
        if !s.pos.is_finite() || !s.vel.is_finite() || s.pos.abs().max_element() > 4000.0 {
            return;
        }
        let active = Outfit::unpack(s.outfit);
        let fastest = if active.active.uncapped && active.loadout.back == BackGear::Uncapper { MAX_UNCAPPED } else { MAX_SPEED };
        s.vel = s.vel.clamp_length_max(fastest);
        let now = Instant::now();
        if let Some((last_time, last)) = p.latest {
            if time <= last_time {
                return; // late or duplicated
            }
            let dt = (time - last_time) as f32 / 1000.0;
            // Trust neither clock alone: use whichever says more time went by.
            let real = (now - p.latest_at).as_secs_f32().max(dt.min(0.25));
            let legal = last.pos.distance(s.pos) <= fastest * real + 1.5;
            if last.warp != s.warp || !legal {
                // Teleported: fine for exploring, but it ends a timed run unless it
                // was a respawn at the last ring.
                if !legal && last.warp == s.warp {
                    s.warp = s.warp.wrapping_add(128);
                }
                for (c, run) in p.runs.iter_mut().enumerate() {
                    run.warped(&self.gates[c], s.pos, dt);
                }
            } else {
                // Gear is timed apart, and one moment of it makes a run one with gear.
                let geared = !active.loadout.trial_legal();
                for (c, run) in p.runs.iter_mut().enumerate() {
                    if !self.kits[c].worn(&active.loadout) {
                        run.reset();
                        continue;
                    }
                    let event = run.update(&self.gates[c], last.pos, s.pos, dt);
                    if run.time == 0.0 {
                        p.run_began[c] = now;
                        p.run_geared[c] = geared;
                    }
                    p.run_geared[c] |= geared;
                    if let Some(TrialEvent::Finished(t)) = event {
                        // A slowed-down sender clock would shrink the time: the run
                        // cannot be shorter than what passed here.
                        let real = (now - p.run_began[c]).as_secs_f32();
                        if t > real * 0.97 - TRIAL_SLACK {
                            p.measured.insert((c as u8, p.run_geared[c]), t);
                        }
                    }
                }
            }
        }
        let (id, was) = (p.id, p.latest);
        p.latest = Some((time, s));
        p.latest_at = now;
        if let Some((_, last)) = was {
            let clock = self.clock_ms();
            let legal = active.loadout.trial_legal();
            let news: Vec<RaceState> = self
                .races
                .iter_mut()
                .filter(|r| r.has(id))
                .filter_map(|r| {
                    let fair = legal || r.state.geared;
                    r.moved(id, last.pos, s.pos, last.warp != s.warp, fair, clock).then(|| r.state.clone())
                })
                .collect();
            news.into_iter().for_each(|r| self.announce(ServerEvent::Race(r)));
        }
    }

    fn leave_races(&mut self, id: PlayerId) {
        let left: Vec<RaceState> = self.races.iter_mut().filter_map(|r| r.leave(id).then(|| r.state.clone())).collect();
        left.into_iter().for_each(|r| self.announce(ServerEvent::Race(r)));
    }

    /// Whatever was smashed is back on its hinges after a while. Every game does that by
    /// itself, so there is nothing to send.
    fn mend_doors(&mut self) {
        self.doors.retain(|_, (act, at)| *act != DoorAct::Smash || at.elapsed().as_secs_f32() < DOOR_BACK);
    }

    fn tell_others(&mut self, i: usize, ev: ServerEvent) {
        for (_, p) in self.players.iter_mut().enumerate().filter(|(k, _)| *k != i) {
            p.channel.push(ev.clone());
        }
    }

    fn client_event(&mut self, i: usize, ev: ClientEvent) {
        match ev {
            ClientEvent::Chat(text) => {
                let p = &mut self.players[i];
                let text = clean(&text, MAX_CHAT);
                if text.is_empty() || p.chat_tokens < 1.0 {
                    return;
                }
                p.chat_tokens -= 1.0;
                let (from, name) = (p.id, p.name.clone());
                self.say(format_args!("<{name}> {text}"));
                self.announce(ServerEvent::Chat { from, text });
            }
            ClientEvent::Springs(at) => {
                let p = &mut self.players[i];
                // Only near where they are, or have just been.
                let here = p.latest.map_or(Vec3::ZERO, |l| l.1.pos);
                let at: Vec<Vec3> = at.into_iter().filter(|v| v.is_finite()).take(MAX_SPRINGS).filter(|v| p.springs.contains(v) || v.distance(here) < 40.0).collect();
                p.springs = at.clone();
                let ev = ServerEvent::Springs { owner: p.id, at };
                self.tell_others(i, ev);
            }
            ClientEvent::Lines(at) => {
                let p = &mut self.players[i];
                let here = p.latest.map_or(Vec3::ZERO, |l| l.1.pos);
                // As long as they can be, and with one end near whoever set them.
                let sane = |(a, b): &(Vec3, Vec3)| a.is_finite() && b.is_finite() && (4.0..80.0).contains(&a.distance(*b)) && a.distance(here).min(b.distance(here)) < 90.0;
                let at: Vec<_> = at.into_iter().take(MAX_LINES).filter(|l| p.lines.contains(l) || sane(l)).collect();
                p.lines = at.clone();
                let ev = ServerEvent::Lines { owner: p.id, at };
                self.tell_others(i, ev);
            }
            ClientEvent::Door { index, act } => {
                let Some(d) = self.ways.get(index as usize).copied() else { return };
                self.mend_doors();
                let p = &mut self.players[i];
                let (by, now) = (p.id, self.doors.get(&index).map_or(DoorAct::Shut, |d| d.0));
                // Near it, with something that can be done to such a door, and not as a flood.
                let near = p.latest.is_some_and(|l| l.1.pos.distance(d.pos) < 14.0 + l.1.vel.length() * 0.4);
                let can = if d.kind == DoorKind::Pane { act == DoorAct::Smash } else { act != DoorAct::Smash || d.kind == DoorKind::Red };
                if !near || !can || p.door_tokens < 1.0 {
                    // Then it stays as it is, and they are told.
                    p.channel.push(ServerEvent::Door { by, index, act: now, ago: 0 });
                    return;
                }
                p.door_tokens -= 1.0;
                match act {
                    DoorAct::Shut => self.doors.remove(&index),
                    _ => self.doors.insert(index, (act, Instant::now())),
                };
                self.announce(ServerEvent::Door { by, index, act, ago: 0 });
            }
            ClientEvent::Climate(choice) => {
                // One sky for all: whoever has been here longest looks after it.
                if i > 0 {
                    let first = self.players[0].name.clone();
                    self.players[i].channel.push(ServerEvent::Notice(format!("Only {first} can change the sky here")));
                    return;
                }
                let clock = self.clock();
                self.climate.choose(choice, clock);
                let ev = ServerEvent::Climate(self.climate);
                self.announce(ev);
            }
            ClientEvent::Mode(ask) => {
                use shared::modes::{HideSeekMatch, ModeAsk, ModeSnapshot, TagMatch, TagVariant};
                let sender_id = self.players[i].id;
                match ask {
                    ModeAsk::SetRank(tier) => {
                        let t = tier.min(6);
                        self.players[i].rank_tier = t;
                        self.announce(ServerEvent::Rank { id: sender_id, tier: t });
                    }
                    ModeAsk::Leave => {
                        self.mode_state = None;
                        self.announce(ServerEvent::Mode(ModeSnapshot::default()));
                    }
                    ModeAsk::StartTag(variant) => {
                        let roster: Vec<_> = self
                            .players
                            .iter()
                            .map(|p| (p.id, p.name.clone(), p.latest.map_or(Vec3::ZERO, |l| l.1.pos)))
                            .collect();
                        let t = TagMatch::new(variant, false, roster, sender_id);
                        let snap = t.snapshot(0);
                        self.mode_state = Some(ServerMode::Tag(t));
                        self.mode_tick_acc = 0.0;
                        self.announce(ServerEvent::Mode(snap));
                    }
                    ModeAsk::StartRankedTag => {
                        let roster: Vec<_> = self
                            .players
                            .iter()
                            .map(|p| (p.id, p.name.clone(), p.latest.map_or(Vec3::ZERO, |l| l.1.pos)))
                            .collect();
                        let t = TagMatch::new(TagVariant::Classic, true, roster, sender_id);
                        let snap = t.snapshot(0);
                        self.mode_state = Some(ServerMode::Tag(t));
                        self.mode_tick_acc = 0.0;
                        self.announce(ServerEvent::Mode(snap));
                    }
                    ModeAsk::StartFloorIsLava => {
                        let roster: Vec<_> = self
                            .players
                            .iter()
                            .map(|p| (p.id, p.name.clone(), p.latest.map_or(Vec3::new(0.0, 0.05, 118.0), |l| l.1.pos)))
                            .collect();
                        let l = shared::modes::LavaMatch::new(Vec3::new(0.0, 286.5, 0.0), roster);
                        let snap = l.snapshot();
                        self.mode_state = Some(ServerMode::Lava(l));
                        self.mode_tick_acc = 0.0;
                        self.announce(ServerEvent::Mode(snap));
                    }
                    ModeAsk::StartHideSeek => {
                        let center = self.players[i].latest.map_or(Vec3::ZERO, |l| l.1.pos);
                        let roster: Vec<_> = self
                            .players
                            .iter()
                            .map(|p| (p.id, p.name.clone(), p.latest.map_or(center, |l| l.1.pos)))
                            .collect();
                        let h = HideSeekMatch::new(center, roster, sender_id);
                        let snap = h.snapshot();
                        self.mode_state = Some(ServerMode::HideSeek(h));
                        self.mode_tick_acc = 0.0;
                        self.announce(ServerEvent::Mode(snap));
                    }
                }
            }
            ClientEvent::Race(ask) => {
                let id = self.players[i].id;
                let changed = match ask {
                    RaceAsk::Join(k) => {
                        let Some(r) = self.races.get(k as usize) else { return };
                        if !r.open() && !r.has(id) {
                            self.players[i].channel.push(ServerEvent::Notice("That race is on. Wait for the finish".into()));
                            return;
                        }
                        if !r.has(id) {
                            self.leave_races(id);
                        }
                        self.races[k as usize].join(id).then_some(k as usize)
                    }
                    RaceAsk::Leave => {
                        self.leave_races(id);
                        None
                    }
                    RaceAsk::Ready(yes) => self.races.iter_mut().position(|r| r.ready(id, yes)),
                    RaceAsk::Geared(yes) => self.races.iter_mut().position(|r| r.geared(id, yes)),
                };
                if let Some(k) = changed {
                    let state = self.races[k].state.clone();
                    self.announce(ServerEvent::Race(state));
                }
            }
            ClientEvent::Finish { course, geared, ms } => {
                let p = &mut self.players[i];
                let Some(real) = p.measured.remove(&(course, geared)) else { return };
                if (real - ms as f32 / 1000.0).abs() > TRIAL_SLACK {
                    let name = p.name.clone();
                    self.say(format_args!("! {name}: claimed {ms} ms on course {course}, measured {real:.2} s"));
                    return;
                }
                let name = p.name.clone();
                self.record(course as usize, geared, name, ms);
            }
        }
    }

    fn record(&mut self, course: usize, geared: bool, name: String, ms: u32) {
        let label = format!("{}{}", self.course_names[course], if geared { " (geared)" } else { "" });
        let board = &mut self.boards[course][geared as usize];
        let first = board.first().is_none_or(|b| ms < b.ms);
        match board.iter_mut().find(|b| b.name == name) {
            Some(b) if b.ms <= ms => return,
            Some(b) => b.ms = ms,
            None => board.push(BoardEntry { name: name.clone(), ms }),
        }
        board.sort_by_key(|b| b.ms);
        board.truncate(BOARD_SIZE);
        let top = board.clone();
        self.announce(ServerEvent::Board { course: course as u8, geared, top });
        let text = if first { format!("{name} set a new record on {label}: {}", format_ms(ms)) } else { format!("{name} finished {label} in {}", format_ms(ms)) };
        self.say(&text);
        self.announce(ServerEvent::Notice(text));
        self.save_board();
    }

    fn broadcast(&mut self) {
        self.tick += 1;
        let now = Instant::now();
        while let Some(i) = self.players.iter().position(|p| now - p.heard > self.cfg.timeout || p.channel.backlog() > 2000) {
            self.drop_player(i, "timed out");
        }
        let clock = self.clock_ms();
        let news: Vec<RaceState> = self.races.iter_mut().filter_map(|r| r.tick(clock).then(|| r.state.clone())).collect();
        news.into_iter().for_each(|r| self.announce(ServerEvent::Race(r)));
        let refill = 1.0 / self.cfg.hz as f32;
        if let Some(ms) = &mut self.mode_state {
            let mut broadcast_now = false;
            for p in &self.players {
                if let Some((_, st)) = p.latest {
                    match ms {
                        ServerMode::Tag(t) => {
                            t.update_pos(p.id, st.pos);
                            t.update_dropkick(p.id, st.state == shared::movement::MoveState::Dropkick);
                        }
                        ServerMode::HideSeek(h) => h.update_pos(p.id, st.pos),
                        ServerMode::Lava(l) => l.update_pos(p.id, st.pos),
                    }
                }
            }
            match ms {
                ServerMode::Tag(t) => {
                    if t.step(refill).is_some() || t.finished {
                        broadcast_now = true;
                    }
                }
                ServerMode::HideSeek(h) => {
                    let (pulsed, cap) = h.step(refill);
                    if pulsed || cap.is_some() || h.phase == shared::modes::HideSeekPhase::Finished {
                        broadcast_now = true;
                    }
                }
                ServerMode::Lava(l) => {
                    let was_phase = l.phase;
                    let (elim, won) = l.step(refill);
                    if !elim.is_empty() || won.is_some() || l.phase != was_phase || l.phase == shared::modes::LavaPhase::Finished {
                        broadcast_now = true;
                    }
                }
            }
            self.mode_tick_acc += refill;
            if broadcast_now || self.mode_tick_acc >= 0.25 {
                self.mode_tick_acc = 0.0;
                let snap = match ms {
                    ServerMode::Tag(t) => t.snapshot(0),
                    ServerMode::HideSeek(h) => h.snapshot(),
                    ServerMode::Lava(l) => l.snapshot(),
                };
                self.announce(ServerEvent::Mode(snap));
            }
        }
        for p in &mut self.players {
            p.chat_tokens = (p.chat_tokens + refill).min(4.0);
            p.door_tokens = (p.door_tokens + refill * DOOR_RATE).min(DOOR_BURST);
        }
        let entries: Vec<Entry> = self
            .players
            .iter()
            .filter_map(|p| p.latest.map(|(time, s)| Entry { id: p.id, time, state: s.into() }))
            .collect();
        for p in &self.players {
            let mut events = p.channel.pending(600);
            let (echo, held) = p.latest.map_or((0, 0), |l| (l.0, (now - p.latest_at).as_millis().min(60_000) as u16));
            // Split the room so each datagram stays below the MTU.
            let mut others = entries.iter().filter(|e| e.id != p.id).copied().peekable();
            let mut first = true;
            while first || others.peek().is_some() {
                let room = if events.is_empty() { 24 } else { 11 };
                let players: Vec<Entry> = others.by_ref().take(room).collect();
                let packet = ServerPacket::Snapshot {
                    tick: self.tick,
                    clock,
                    echo: if first { echo } else { 0 },
                    held,
                    ack: p.channel.ack(),
                    events: std::mem::take(&mut events),
                    players,
                };
                let data = encode(&packet);
                debug_assert!(data.len() <= MAX_PACKET, "{} byte packet", data.len());
                let _ = self.socket.send_to(&data, p.addr);
                first = false;
            }
        }
    }

    // --- leaderboard file: one `course<TAB>ms<TAB>name` line per entry, with ----
    // --- `+gear` after the course where it was run with some ---------------------

    fn load_board(&mut self) {
        let Some(text) = self.cfg.board.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) else { return };
        for line in text.lines() {
            let mut f = line.splitn(3, '\t');
            if let (Some(c), Some(ms), Some(name)) = (f.next(), f.next(), f.next())
                && let (c, geared) = c.strip_suffix(GEARED).map_or((c, false), |c| (c, true))
                && let Some(i) = self.course_names.iter().position(|n| *n == c)
                && let Ok(ms) = ms.parse()
            {
                self.boards[i][geared as usize].push(BoardEntry { name: clean(name, MAX_NAME), ms });
            }
        }
        for b in self.boards.iter_mut().flatten() {
            b.sort_by_key(|e| e.ms);
            b.truncate(BOARD_SIZE);
        }
    }

    fn save_board(&self) {
        let Some(path) = &self.cfg.board else { return };
        let mut text = String::new();
        for (c, b) in self.course_names.iter().zip(&self.boards) {
            for (k, e) in b.iter().enumerate().flat_map(|(k, b)| b.iter().map(move |e| (k, e))) {
                text += &format!("{c}{}\t{}\t{}\n", if k == 1 { GEARED } else { "" }, e.ms, e.name);
            }
        }
        if let Err(e) = std::fs::write(path, text) {
            eprintln!("could not save leaderboard to {}: {e}", path.display());
        }
    }
}

/// Unpredictable session token without pulling in a crypto crate: std seeds its
/// hasher from the operating system.
fn secret() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
    (h.finish() as u32).max(1)
}

/// A server running on its own thread; stops when dropped.
pub struct Hosted {
    pub addr: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Hosted {
    pub fn start(addr: impl ToSocketAddrs, cfg: Config) -> std::io::Result<Self> {
        let mut server = Server::bind(addr, cfg)?;
        let addr = server.local_addr();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::Builder::new().name("skyline-server".into()).spawn(move || server.run(&flag))?;
        Ok(Self { addr, stop, thread: Some(thread) })
    }

    /// Stop and report whether the server thread ended without panicking.
    pub fn shutdown(mut self) -> bool {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.take().is_none_or(|t| t.join().is_ok())
    }
}

impl Drop for Hosted {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
