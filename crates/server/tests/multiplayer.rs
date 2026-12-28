//! Real server, real sockets, headless clients running the real controller.

use server::{Config, Hosted};
use shared::bot::Bot;
use shared::city::City;
use shared::glam::Vec3;
use shared::interp::Track;
use shared::loadout::{Active, BackGear, Glove, LeftGear, LegGear, Loadout, Outfit};
use shared::movement::{DoorAct, MoveEvent, MoveInput, MoveState, PlayerSim, STAND, Tuning, yaw_of};
use shared::world::{CollisionWorld, DoorKind};
use shared::net::{NetClient, NetEvent, Status, Weather};
use shared::protocol::{PlayerId, PlayerState};
use shared::trials::{Run, TrialEvent};
use shared::{BoxWorld, SIM_DT};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

fn city() -> &'static (City, BoxWorld) {
    static C: OnceLock<(City, BoxWorld)> = OnceLock::new();
    C.get_or_init(|| {
        let c = City::generate(shared::DEFAULT_SEED);
        let w = c.world();
        (c, w)
    })
}

fn host() -> Hosted {
    Hosted::start("127.0.0.1:0", Config { quiet: true, timeout: Duration::from_millis(900), ..Default::default() }).unwrap()
}

/// A headless player: controller, bot, network and remote playback.
struct Peer {
    net: NetClient,
    sim: PlayerSim,
    bot: Bot,
    tracks: HashMap<PlayerId, Track>,
    log: Vec<NetEvent>,
    seen_states: HashSet<MoveState>,
    clock: Instant,
    ticks: u64,
    warp: u8,
    level: u32,
    /// Stamp of the last packet of a run played fast.
    last_sent: u32,
    /// Newest raw state heard from each player.
    last: HashMap<PlayerId, PlayerState>,
    /// Held inputs over time, instead of the bot.
    script: Option<fn(f32, &mut MoveInput)>,
    script_t: f32,
    scripted: Option<fn(f32, &mut MoveInput)>,
    /// The same, for techniques that depend on what the body is doing.
    keys: Option<Move>,
    /// A city of one's own, with doors as this player knows them.
    world: Option<std::sync::Arc<BoxWorld>>,
}

impl Peer {
    fn join(host: &Hosted, name: &str, course: usize, weather: Weather) -> Self {
        let path = city().0.courses[course].path.clone();
        let net = NetClient::connect(host.addr, name).unwrap().with_weather(weather);
        Self {
            net,
            sim: PlayerSim::new(path[0].pos + Vec3::Y * 0.05, yaw_of(path[1].pos - path[0].pos)),
            bot: Bot::new(path.clone(), path[0].pos),
            tracks: HashMap::new(),
            log: vec![],
            seen_states: HashSet::new(),
            clock: Instant::now(),
            ticks: 0,
            warp: 0,
            level: 1,
            last_sent: 0,
            last: HashMap::new(),
            script: None,
            script_t: 0.0,
            scripted: None,
            keys: None,
            world: None,
        }
    }

    fn state(&self) -> PlayerState {
        PlayerState {
            pos: self.sim.pos,
            vel: self.sim.vel,
            yaw: self.sim.yaw,
            pitch: self.sim.pitch,
            state: self.sim.state,
            tier: self.sim.flow.tier,
            warp: self.warp,
            hook: self.sim.cable(),
            outfit: self.sim.outfit(self.level).pack(),
        }
    }

    /// Catch up with real time, sending at 60 Hz. `play` lets the bot run.
    fn pump(&mut self, play: bool) {
        let (c, w) = city();
        let own = self.world.clone();
        let w = own.as_deref().unwrap_or(w);
        let due = (self.clock.elapsed().as_secs_f64() * shared::SIM_HZ) as u64;
        while self.ticks < due {
            self.ticks += 1;
            let mut input = if play { self.bot.think(&self.sim, w, SIM_DT) } else { MoveInput { yaw: self.sim.yaw, ..Default::default() } };
            if let Some(f) = self.script.take() {
                (self.scripted, self.script_t) = (Some(f), 0.0);
            }
            if let Some(f) = self.scripted {
                self.script_t += SIM_DT;
                f(self.script_t, &mut input);
            }
            if let Some(f) = self.keys {
                self.script_t += SIM_DT;
                f(&self.sim, self.script_t, &mut input);
            }
            self.sim.step(&input, w, &c.features, &Tuning::default(), SIM_DT);
            // What the game does with these: a blink is a jump cut, and pads are
            // announced when they change.
            for e in self.sim.events.drain(..) {
                match e {
                    MoveEvent::Blink { .. } => self.warp = self.warp.wrapping_add(1),
                    MoveEvent::SpringSet(_) => self.net.springs(&self.sim.springs),
                    MoveEvent::LineSet(..) | MoveEvent::LineBack(_) => self.net.lines(&self.sim.lines),
                    MoveEvent::Door { index, act } => self.net.door(index, act),
                    _ => {}
                }
            }
            for t in self.tracks.values_mut() {
                t.advance(SIM_DT as f64);
            }
            if self.ticks.is_multiple_of(2) {
                self.net.send(Some(self.state()));
            }
        }
        let now = self.clock.elapsed().as_secs_f64();
        for ev in self.net.poll() {
            if let NetEvent::State { id, time, state } = &ev {
                self.tracks.entry(*id).or_default().push(*time, now, *state);
                self.seen_states.insert(state.state);
                self.last.insert(*id, *state);
            } else {
                if let NetEvent::Door { index, act, .. } = &ev {
                    w.set_door(*index, *act != DoorAct::Shut);
                }
                self.log.push(ev);
            }
        }
    }

    fn heard(&self, f: impl Fn(&NetEvent) -> bool) -> bool {
        self.log.iter().any(f)
    }
}

fn wait(max: f32, what: &str, peers: &mut [&mut Peer], play: bool, mut f: impl FnMut(&[&mut Peer]) -> bool) {
    let t = Instant::now();
    while !f(peers) {
        for p in peers.iter_mut() {
            p.pump(play);
        }
        std::thread::sleep(Duration::from_millis(1));
        assert!(t.elapsed().as_secs_f32() < max, "timed out waiting for: {what}");
    }
}

#[test]
fn two_clients_play_together() {
    let host = host();
    let mut a = Peer::join(&host, "Ada", 0, Weather::default());
    let mut b = Peer::join(&host, "Bo", 0, Weather::default());

    // Join: both connect, get the same city, and learn each other's names.
    wait(5.0, "join", &mut [&mut a, &mut b], false, |p| {
        p.iter().all(|p| p.net.status() == Status::Connected && p.net.players.len() == 2)
    });
    assert_ne!(a.net.id, b.net.id);
    assert!(a.heard(|e| matches!(e, NetEvent::Joined { name, .. } if name == "Bo")));
    assert!(b.heard(|e| matches!(e, NetEvent::Joined { name, .. } if name == "Ada")));
    let seed = |p: &Peer| p.log.iter().find_map(|e| if let NetEvent::Connected { seed, .. } = e { Some(*seed) } else { None });
    assert_eq!(seed(&a), Some(shared::DEFAULT_SEED));
    assert_eq!(seed(&a), seed(&b));
    let colors: HashSet<u8> = a.net.players.values().map(|p| p.1).collect();
    assert_eq!(colors.len(), 2, "players share an accent colour");

    // Movement: Ada runs the beginner course while Bo watches.
    let start = a.sim.pos;
    let id = a.net.id;
    wait(20.0, "Bo to see Ada run and jump", &mut [&mut a, &mut b], true, |p| {
        p[0].sim.pos.distance(start) > 45.0 && p[1].seen_states.contains(&MoveState::Air)
    });
    let shown = b.tracks.get_mut(&id).expect("Bo never saw Ada").advance(0.0).unwrap();
    let error = shown.pos.distance(a.sim.pos);
    println!("Bo sees Ada {error:.2} m behind, rtt {:.1} ms", b.net.stats.rtt_ms);
    assert!(error < 3.0, "replicated position is {error} m off");
    assert!(b.seen_states.contains(&MoveState::Run), "{:?}", b.seen_states);

    // Chat reaches everyone, sender included, exactly once and in order.
    a.net.chat("race you to the spire");
    a.net.chat("  go!\n ");
    wait(3.0, "chat", &mut [&mut a, &mut b], false, |p| {
        p.iter().all(|p| p.heard(|e| matches!(e, NetEvent::Chat { text, .. } if text == "go!")))
    });
    let lines: Vec<(&str, &str)> = b
        .log
        .iter()
        .filter_map(|e| if let NetEvent::Chat { name, text, .. } = e { Some((name.as_str(), text.as_str())) } else { None })
        .collect();
    assert_eq!(lines, [("Ada", "race you to the spire"), ("Ada", "go!")]);

    // Clean disconnect.
    let gone = a.net.id;
    a.net.leave();
    wait(3.0, "leave notice", &mut [&mut b], false, |p| p[0].heard(|e| matches!(e, NetEvent::Left { id, name } if *id == gone && name == "Ada")));
    assert_eq!(b.net.players.len(), 1);
    assert_eq!(b.net.status(), Status::Connected);
    drop(b);
    assert!(host.shutdown(), "server thread panicked");
}

/// Keys and view for one technique, as a function of the controller's own state.
type Move = fn(&PlayerSim, f32, &mut MoveInput);
/// Name, start, velocity, view, states to be seen, speed to be seen at, keys.
type Scene = (&'static str, Vec3, Vec3, f32, &'static [MoveState], f32, Move);

#[test]
fn every_new_move_is_seen_by_others() {
    let host = host();
    let mut a = Peer::join(&host, "Ada", 0, Weather::default());
    let mut b = Peer::join(&host, "Bo", 0, Weather::default());
    wait(5.0, "join", &mut [&mut a, &mut b], false, |p| p.iter().all(|p| p.net.players.len() == 2));
    let (c, w) = city();
    let ada = a.net.id;

    // A roof edge with nothing in front of it, and the wall below as the place to
    // climb: the foot of the same building, if the street there is clear.
    let edge = c
        .buildings
        .iter()
        .find_map(|b| {
            let at = Vec3::new(b.max.x - 0.9, b.roof + 0.04, b.center().y);
            let foot = Vec3::new(b.max.x + 0.6, 0.2, b.center().y);
            let clear = !w.overlaps(STAND, at) && !w.overlaps(STAND, at + Vec3::X * 1.5 + Vec3::Y * 0.5);
            let deep = w.cast_ray(at + Vec3::X * 1.5, Vec3::NEG_Y, 15.0).is_none();
            let street = !w.overlaps(STAND, foot) && w.cast_capsule(STAND, foot, Vec3::Y, 9.0).is_none() && w.cast_capsule(STAND, foot, Vec3::X, 5.0).is_none();
            (clear && deep && street).then_some((at, foot))
        })
        .expect("some building has a clear edge");

    // Wallrun Alley: its first wall, and the rail across its second deck.
    let (wall, rail) = (Vec3::new(125.0, 66.6, -298.35), Vec3::new(180.5, 66.06, -300.0));
    let east = -std::f32::consts::FRAC_PI_2;
    let moves: [Scene; 5] = [
        ("dropdown", edge.0, Vec3::ZERO, 0.0, &[MoveState::Dropdown], 0.0, |_, t, i| i.down = (0.2..0.3).contains(&t)),
        ("climb boost", edge.1, Vec3::ZERO, -east, &[MoveState::WallClimb, MoveState::Boost], 0.0, |p, t, i| {
            i.wish.y = 1.0;
            let hold = p.state == MoveState::WallClimb;
            i.jump = t > 0.1 && (!hold || p.state_t > 0.1) && p.wcb_charges == 2;
            if hold || p.wcb_charges < 2 {
                (i.yaw, i.pitch) = (-std::f32::consts::FRAC_PI_2, 1.0);
            } else {
                i.yaw = std::f32::consts::FRAC_PI_2;
            }
        }),
        ("downshift", edge.0 + Vec3::new(3.0, 30.0, 0.0), Vec3::ZERO, 0.0, &[MoveState::Downshift], 0.0, |_, t, i| {
            i.charge = (0.1..0.4).contains(&t);
            i.crouch = (0.2..0.4).contains(&t);
        }),
        ("wallrun dash", wall, Vec3::new(10.7, 3.0, 0.0), east - 0.12, &[MoveState::WallrunR], 13.8, |_, t, i| {
            i.wish.y = 1.0;
            i.jump = (0.0..0.22).contains(&t) || (0.26..0.4).contains(&t);
        }),
        ("speed vault", rail, Vec3::new(24.0, 0.0, 0.0), east, &[MoveState::Vault, MoveState::Slide], 23.0, |p, t, i| {
            i.wish.y = 1.0;
            i.swap = t < 0.05;
            i.jump = p.pos.x > 183.5 && p.state != MoveState::Vault;
            i.down = t > 0.3;
        }),
    ];
    for (name, at, vel, yaw, states, speed, keys) in moves {
        a.sim.teleport(at, yaw);
        a.sim.vel = vel;
        a.warp += 1;
        a.seen_states.clear();
        b.seen_states.clear();
        a.keys = Some(keys);
        a.script_t = 0.0;
        let mut fastest = 0f32;
        wait(4.0, name, &mut [&mut a, &mut b], false, |p| {
            let v = p[1].last.get(&ada).map_or(Vec3::ZERO, |s| s.vel);
            fastest = fastest.max(Vec3::new(v.x, 0.0, v.z).length());
            states.iter().all(|s| p[1].seen_states.contains(s)) && fastest >= speed
        });
        // Played back from the jitter buffer it is the same technique, in the
        // same place.
        let shown = b.tracks.get_mut(&ada).and_then(|t| t.advance(0.0)).expect("Bo sees Ada");
        assert!(shown.pos.distance(a.sim.pos) < 6.0, "{name}: shown {} m away", shown.pos.distance(a.sim.pos));
    }
    assert!(host.shutdown(), "server thread panicked");
}

#[test]
fn stays_smooth_at_200ms_round_trip() {
    let host = host();
    let bad = Weather { delay: Duration::from_millis(50), jitter: Duration::from_millis(20), loss: 0.03 };
    let mut a = Peer::join(&host, "Far", 1, bad);
    let mut b = Peer::join(&host, "Away", 1, bad);
    wait(8.0, "join over a bad link", &mut [&mut a, &mut b], false, |p| p.iter().all(|p| p.net.players.len() == 2));
    let id = a.net.id;
    // Watch Ada through Bo's jitter buffer while she wallruns.
    let mut last: Option<PlayerState> = None;
    let (mut worst, mut frames) = (0f32, 0);
    let t = Instant::now();
    let mut drawn = Instant::now();
    while t.elapsed().as_secs_f32() < 6.0 {
        // A computer with too much to do lets this test itself wait. Whoever runs on for that
        // long is further on, and has not jumped.
        let held_up = drawn.elapsed().as_secs_f32() > 0.030;
        drawn = Instant::now();
        a.pump(true);
        b.pump(false);
        if let Some(track) = b.tracks.get_mut(&id)
            && let Some(s) = track.advance(0.0)
        {
            if t.elapsed().as_secs_f32() > 2.0 && !held_up && let Some(l) = last {
                worst = worst.max(s.pos.distance(l.pos));
                frames += 1;
            }
            last = Some(s);
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    println!("rtt {:.0} ms, worst movement between {frames} frames: {worst:.2} m", b.net.stats.rtt_ms);
    assert!((90.0..230.0).contains(&b.net.stats.rtt_ms), "{}", b.net.stats.rtt_ms);
    assert!(frames > 200 && worst < 1.2, "remote player jumped {worst} m in one frame");
    // Reliable events still arrive.
    a.net.chat("made it");
    wait(5.0, "chat over a bad link", &mut [&mut a, &mut b], false, |p| p[1].heard(|e| matches!(e, NetEvent::Chat { text, .. } if text == "made it")));
}

#[test]
fn silent_players_time_out_and_bad_input_is_survived() {
    let host = host();
    let mut a = Peer::join(&host, "Same", 0, Weather::default());
    let mut b = Peer::join(&host, "Same", 0, Weather::default());
    wait(5.0, "join", &mut [&mut a, &mut b], false, |p| p.iter().all(|p| p.net.players.len() == 2));
    let names: HashSet<String> = a.net.players.values().map(|p| p.0.clone()).collect();
    assert_eq!(names.len(), 2, "duplicate names were not resolved: {names:?}");

    // Junk, truncated packets and impossible states must not hurt anyone.
    let raw = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let mut rng = shared::rng::Rng::new(1);
    for n in 0..400 {
        let junk: Vec<u8> = [0x5B, 0xA7].into_iter().chain((0..n % 90).map(|_| rng.next_u64() as u8)).collect();
        raw.send_to(&junk, host.addr).unwrap();
    }
    b.sim.pos = Vec3::splat(f32::NAN);
    b.net.send(Some(b.state()));

    // Bo's process "dies": no goodbye, just silence.
    let gone = b.net.id;
    wait(4.0, "timeout", &mut [&mut a], false, |p| p[0].heard(|e| matches!(e, NetEvent::Left { id, .. } if *id == gone)));
    assert!(a.tracks.get_mut(&gone).and_then(|t| t.advance(0.0)).is_none_or(|s| s.pos.is_finite()));
    std::mem::forget(b.net);
    assert!(host.shutdown(), "server thread panicked");
}

#[test]
fn leaderboard_accepts_real_runs_and_rejects_claims() {
    let host = host();
    let mut a = Peer::join(&host, "Racer", 0, Weather::default());
    wait(5.0, "join", &mut [&mut a], false, |p| p[0].net.players.len() == 1);
    // A made-up time is ignored.
    a.net.finish(0, false, 1_000);
    let (c, _) = city();
    let of = |name: &str| c.courses.iter().position(|c| c.name == name).unwrap();
    // One without gear, one that cannot be done without, and that first one in gloves
    // with a rail on: three boards, or rather two courses with a board for either kind.
    let (alley, rail) = (of("Downtown Wallrun Alley"), of("Rail Works"));
    let bare = fast_run(&mut a, alley, Loadout::default());
    let kit = Loadout { left: LeftGear::MagRail, ..Default::default() };
    let geared = fast_run(&mut a, rail, kit);
    let both = fast_run(&mut a, alley, kit);
    let top = |a: &Peer, k: usize, g: bool| a.log.iter().rev().find_map(|e| if let NetEvent::Board { course, geared, top } = e { (*course == k as u8 && *geared == g).then(|| top.clone()) } else { None });
    for (k, g, ms) in [(alley, false, bare), (rail, true, geared), (alley, true, both)] {
        let board = top(&a, k, g).unwrap_or_else(|| panic!("no board for {} geared {g}", c.courses[k].name));
        assert_eq!((board[0].name.as_str(), board[0].ms), ("Racer", ms));
    }
    assert!(top(&a, rail, false).is_none(), "nobody can have done that without a rail");
    assert!(!a.heard(|e| matches!(e, NetEvent::Board { course: 0, .. })), "fake time was accepted");
}

/// A real run, timed the way the game does it but fast-forwarded: packets are stamped
/// with simulated time, a few of them per real millisecond. Gives back the time.
fn fast_run(a: &mut Peer, index: usize, worn: Loadout) -> u32 {
    let (c, w) = city();
    let course = &c.courses[index];
    let path = course.path.clone();
    a.sim = PlayerSim::new(path[0].pos + Vec3::Y * 0.05, yaw_of(path[1].pos - path[0].pos));
    a.sim.loadout = worn;
    a.bot = Bot::new(path.clone(), path[0].pos);
    a.warp += 1;
    let base = a.last_sent.max(a.net.clock_ms()) + 50;
    let (mut run, mut done, mut ticks, mut on) = (Run::default(), None, 0u32, 0);
    // And a few steps on past the last ring, as anybody does: on the wire places are rounded,
    // and to stop on the very edge of it may be a hair outside for the server.
    while on < 8 {
        on += done.is_some() as u32;
        let before = a.sim.pos;
        let input = a.bot.think(&a.sim, w, SIM_DT);
        a.sim.step(&input, w, &c.features, &Tuning::default(), SIM_DT);
        a.sim.events.clear();
        ticks += 1;
        if done.is_none()
            && let Some(TrialEvent::Finished(t)) = run.update(&course.gates, before, a.sim.pos, SIM_DT)
        {
            done = Some(t);
        }
        if ticks.is_multiple_of(2) || done.is_some() {
            a.last_sent = base + (ticks as f32 * SIM_DT * 1000.0) as u32;
            a.net.send_at(Some(a.state()), a.last_sent);
        }
        if ticks.is_multiple_of(16) {
            a.log.extend(a.net.poll().into_iter().filter(|e| !matches!(e, NetEvent::State { .. })));
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(done.is_some() || a.bot.leg_t < 9.0 && !a.bot.done(), "bot stuck on leg {} at ring {}", a.bot.next, run.next);
    }
    let ms = (done.unwrap() * 1000.0) as u32;
    let geared = !worn.trial_legal();
    a.net.finish(index as u8, geared, ms);
    let t = Instant::now();
    while !a.heard(|e| matches!(e, NetEvent::Board { course, geared: g, .. } if *course == index as u8 && *g == geared)) {
        a.net.send(None);
        a.log.extend(a.net.poll());
        std::thread::sleep(Duration::from_millis(5));
        assert!(t.elapsed().as_secs_f32() < 3.0, "no leaderboard update for {} geared {geared}", course.name);
    }
    ms
}

/// Two players in one race, one of them on a bad line: in at the start, ready, off at the
/// same moment, and both see the same places as they pass the rings.
#[test]
fn a_race_starts_for_all_at_once_and_everybody_sees_who_leads() {
    use shared::protocol::{Phase, RaceAsk, RaceState};
    let host = host();
    let mut a = Peer::join(&host, "Ada", 0, Weather::default());
    let mut b = Peer::join(&host, "Bo", 0, Weather { delay: Duration::from_millis(40), jitter: Duration::from_millis(10), loss: 0.03 });
    let race = |p: &Peer| -> RaceState { p.log.iter().rev().find_map(|e| if let NetEvent::Race(r) = e { Some(r.clone()) } else { None }).unwrap_or_default() };
    wait(5.0, "join", &mut [&mut a, &mut b], false, |p| p.iter().all(|p| p.net.players.len() == 2));
    let (c, _) = city();
    let line = &c.races[0];
    for (k, p) in [&mut a, &mut b].into_iter().enumerate() {
        p.net.race(RaceAsk::Join(0));
        // To their places on the grid.
        p.sim.teleport(line.grid(k) + Vec3::Y * 0.05, line.start_yaw);
        p.bot = Bot::new(line.path.clone(), line.grid(k));
        p.warp += 1;
    }
    wait(4.0, "both in the race", &mut [&mut a, &mut b], false, |p| p.iter().all(|p| race(p).racers.len() == 2));
    a.net.race(RaceAsk::Ready(true));
    wait(4.0, "one of them ready", &mut [&mut a, &mut b], false, |p| p.iter().all(|p| race(p).racers.iter().filter(|r| r.ready).count() == 1));
    assert_eq!(race(&b).phase, Phase::Open);
    b.net.race(RaceAsk::Ready(true));
    wait(4.0, "the countdown", &mut [&mut a, &mut b], false, |p| p.iter().all(|p| matches!(race(p).phase, Phase::Set { .. })));
    let (Phase::Set { go }, Phase::Set { go: same }) = (race(&a).phase, race(&b).phase) else { panic!() };
    assert_eq!(go, same, "one GO for both");
    // Both count down by the clock of the world, and that is the same for both.
    wait(6.0, "GO", &mut [&mut a, &mut b], false, |p| {
        let (x, y) = (p[0].net.world_clock(), p[1].net.world_clock());
        // They settle within a second or two of joining, long before it matters.
        let left = go as f64 / 1000.0 - x.max(y);
        assert!((x - y).abs() < if left < 1.0 { 0.045 } else { 0.12 }, "{x} {y}, {left} s before GO");
        x.min(y) * 1000.0 >= go as f64
    });
    wait(25.0, "two rings each", &mut [&mut a, &mut b], true, |p| {
        p.iter().all(|p| {
            let r = race(p);
            r.racers.len() == 2 && r.racers.iter().all(|r| r.next >= 3 && !r.out)
        })
    });
    let r = race(&a);
    println!("after two rings: {:?}", r.racers.iter().map(|r| (r.id, r.next, r.ms)).collect::<Vec<_>>());
    assert!(matches!(r.phase, Phase::Running { go: g } if g == go));
    assert!(r.racers.iter().all(|r| (2_000..25_000).contains(&r.ms)));
    // In places: whoever has more rings, or had them sooner, is ahead.
    assert!(r.racers.windows(2).all(|w| w[0].next > w[1].next || (w[0].next == w[1].next && w[0].ms <= w[1].ms)));
    // One gives up; the other is alone, and out once they fly off.
    b.net.race(RaceAsk::Leave);
    wait(4.0, "Bo to have left", &mut [&mut a, &mut b], false, |p| race(p[0]).racers.len() == 1);
    a.sim.teleport(line.gates[5], 0.0);
    a.warp += 1;
    wait(4.0, "the end of it", &mut [&mut a, &mut b], false, |p| matches!(race(p[0]).phase, Phase::Over { .. }) && race(p[0]).racers[0].out);
    assert!(host.shutdown());
}

#[test]
fn gear_and_abilities_are_seen_by_others() {
    let host = host();
    let mut a = Peer::join(&host, "Ada", 0, Weather::default());
    let mut b = Peer::join(&host, "Bo", 0, Weather::default());
    a.level = 23;
    a.sim.loadout = Loadout { glove: Glove::Radiant, left: LeftGear::MagRail, back: BackGear::Glider, leg: LegGear::Impact, glove_skin: 5, left_skin: 7, ..Default::default() };
    let worn = a.sim.loadout;
    let id = |p: &Peer| p.net.id;
    wait(5.0, "Bo to see Ada's gear", &mut [&mut a, &mut b], false, |p| {
        let ada = id(p[0]);
        p[1].last.get(&ada).is_some_and(|s| {
            let o = Outfit::unpack(s.outfit);
            o.loadout == worn && o.level == 23
        })
    });

    // A mag discharge in midair beside a tall wall, then the glider.
    let (c, _) = city();
    let tower = c.solids.iter().find(|s| s.role == shared::world::Role::Building && s.half.y > 30.0 && s.collides()).unwrap();
    let side = tower.center + Vec3::new(tower.half.x + 0.8, tower.half.y * 0.4, 0.0);
    a.sim.teleport(side, std::f32::consts::FRAC_PI_2);
    a.warp += 1;
    a.script = Some(|t, i| {
        i.left = (0.05..0.2).contains(&t);
        i.back = (0.5..0.6).contains(&t);
    });
    let ada = a.net.id;
    let before = Outfit::unpack(b.last[&ada].outfit).active.left;
    wait(4.0, "the discharge", &mut [&mut a, &mut b], false, |p| Outfit::unpack(p[1].last[&ada].outfit).active.left != before);
    wait(4.0, "the glider", &mut [&mut a, &mut b], false, |p| {
        let s = &p[1].last[&ada];
        s.state == MoveState::Glide && Outfit::unpack(s.outfit).active.gliding
    });

    // The winch: its anchor travels too, so the cable can be drawn.
    a.sim.loadout.left = LeftGear::Grappler;
    a.sim.teleport(side + Vec3::X * 7.0, std::f32::consts::FRAC_PI_2);
    a.warp += 1;
    a.script = Some(|t, i| i.left = t > 0.05);
    wait(4.0, "the cable", &mut [&mut a, &mut b], false, |p| {
        p[1].last[&ada].hook.is_some_and(|h| h.distance(p[1].last[&ada].pos) > 3.0)
    });
    assert!(host.shutdown(), "server thread panicked");
}

#[test]
fn new_gear_works_across_the_network() {
    let host = host();
    let mut a = Peer::join(&host, "Ada", 0, Weather::default());
    let mut b = Peer::join(&host, "Bo", 0, Weather::default());
    wait(5.0, "join", &mut [&mut a, &mut b], false, |p| p.iter().all(|p| p.net.players.len() == 2));
    let ada = a.net.id;
    let (_, w) = city();
    // High over Wallrun Alley's first deck, with room all round.
    let (deck, sky, east) = (Vec3::new(112.0, 66.06, -300.0), Vec3::new(118.0, 92.0, -300.0), -std::f32::consts::FRAC_PI_2);
    let live = |p: &Peer| p.last.get(&ada).map_or(Active::default(), |s| Outfit::unpack(s.outfit).active);

    // Both slots travel, together with everything else that is worn.
    type Act = (&'static str, Loadout, Vec3, fn(&PlayerSim, f32, &mut MoveInput), fn(Active, Active, &PlayerState) -> bool);
    let wear = |left, back, leg| Loadout { glove: Glove::Twin, left, back, leg, glove_skin: 1, left_skin: 2, ..Default::default() };
    let acts: [Act; 5] = [
        ("pulse", wear(LeftGear::Pulse, BackGear::None, LegGear::None), sky, |_, t, i| i.left = (0.1..0.2).contains(&t), |now, was, _| now.left != was.left),
        ("wingsuit", wear(LeftGear::MagRail, BackGear::Wingsuit, LegGear::Thrusters), sky, |_, t, i| i.back = (0.1..0.2).contains(&t), |now, _, s| now.gliding && s.state == MoveState::Wingsuit),
        ("reset", wear(LeftGear::None, BackGear::Resetter, LegGear::Phase), sky, |_, t, i| i.back = (0.1..0.2).contains(&t), |now, was, _| now.back != was.back),
        (
            "jump jets",
            wear(LeftGear::Clamp, BackGear::Overdrive, LegGear::Thrusters),
            sky,
            |_, t, i| {
                i.back = (0.05..0.1).contains(&t);
                i.crouch = t > 0.15;
                i.jump = (0.2..0.3).contains(&t);
            },
            |now, was, _| now.leg != was.leg && now.overdrive,
        ),
        ("blink", wear(LeftGear::Grappler, BackGear::Springs, LegGear::Phase), deck, |_, t, i| i.leg = (0.1..0.3).contains(&t), |now, was, _| now.leg != was.leg),
    ];
    for (name, worn, at, keys, seen) in acts {
        a.sim.loadout = worn;
        a.sim.teleport(at, east);
        a.warp += 1;
        (a.keys, a.script_t) = (None, 0.0);
        wait(3.0, "the new clothes", &mut [&mut a, &mut b], false, |p| p[1].last.get(&ada).is_some_and(|s| Outfit::unpack(s.outfit).loadout == worn && s.pos.distance(at) < 12.0));
        let was = live(&b);
        let from = a.sim.pos;
        a.keys = Some(keys);
        wait(3.0, name, &mut [&mut a, &mut b], false, |p| p[1].last.get(&ada).is_some_and(|s| seen(live(p[1]), was, s)));
        if name == "blink" {
            // There at once on the other side as well, not sliding across.
            assert!(a.sim.pos.distance(from) > 8.0, "{}", a.sim.pos);
            wait(2.0, "the other end", &mut [&mut a, &mut b], false, |p| {
                p[1].last.get(&ada).is_some_and(|s| s.pos.distance(p[0].sim.pos) < 2.5)
            });
        }
    }

    // Pads reach whoever is there, and whoever joins later.
    a.sim.loadout = wear(LeftGear::None, BackGear::Springs, LegGear::None);
    a.sim.teleport(deck, east);
    a.warp += 1;
    a.script_t = 0.0;
    a.keys = Some(|_, t, i| {
        i.pitch = -0.4;
        i.yaw = -std::f32::consts::FRAC_PI_2 + if t > 0.6 { 0.25 } else { 0.0 };
        i.back = (0.2..0.3).contains(&t) || (0.8..0.9).contains(&t);
    });
    let pads = |p: &Peer| p.log.iter().rev().find_map(|e| if let NetEvent::Springs { owner, at } = e { (*owner == ada).then(|| at.clone()) } else { None }).unwrap_or_default();
    wait(4.0, "two pads", &mut [&mut a, &mut b], false, |p| pads(p[1]).len() == 2);
    assert_eq!(pads(&b), a.sim.springs);
    let mut c = Peer::join(&host, "Cy", 0, Weather::default());
    wait(4.0, "the pads that are already out", &mut [&mut a, &mut b, &mut c], false, |p| pads(p[2]).len() == 2);
    // And they throw other people too.
    c.sim.other_springs = pads(&c);
    c.sim.teleport(c.sim.other_springs[0] + Vec3::Y * 3.0, 0.0);
    c.warp += 1;
    wait(3.0, "Cy to be thrown", &mut [&mut a, &mut b, &mut c], false, |p| p[2].sim.vel.y > 10.0);
    assert!(!w.overlaps(STAND, a.sim.pos + Vec3::Y * 0.1));
    assert!(host.shutdown(), "server thread panicked");
}

/// The gear of the second generation, each piece used by one player and seen by
/// another, over real sockets.
#[test]
fn every_new_slot_and_tool_is_seen_by_others() {
    let host = host();
    let mut a = Peer::join(&host, "Ada", 0, Weather::default());
    let mut b = Peer::join(&host, "Bo", 0, Weather::default());
    wait(5.0, "join", &mut [&mut a, &mut b], false, |p| p.iter().all(|p| p.net.players.len() == 2));
    let ada = a.net.id;
    let east = -std::f32::consts::FRAC_PI_2;
    let (deck, sky) = (Vec3::new(112.0, 66.06, -300.0), Vec3::new(118.0, 120.0, -300.0));
    let live = |p: &Peer| p.last.get(&ada).map_or(Active::default(), |s| Outfit::unpack(s.outfit).active);

    // In reach of an orb with nothing in the way, and nothing right below.
    let (c, w) = city();
    let swing = c
        .features
        .anchors
        .iter()
        .map(|a| *a + Vec3::new(-9.0, -3.6, 0.0))
        .find(|p| w.cast_capsule(STAND, *p, Vec3::X, 12.0).is_none() && w.cast_capsule(STAND, *p, Vec3::NEG_Y, 14.0).is_none() && w.cast_capsule(STAND, *p, Vec3::Y, 6.0).is_none())
        .expect("a free orb");
    type Act = (&'static str, Loadout, Vec3, fn(&PlayerSim, f32, &mut MoveInput), fn(Active, Active, &PlayerState) -> bool);
    let wear = |glove, left, back, leg, hip| Loadout { glove, left, back, leg, hip, glove_skin: 3, left_skin: 6, accent: 11, glowing: true, cycle: 2 };
    use shared::loadout::{BackGear as B, Glove as G, HipGear as H, LeftGear as L, LegGear as R};
    let acts: [Act; 10] = [
        ("a swing", wear(G::Celestial, L::Tether, B::None, R::None, H::None), swing, |_, t, i| (i.pitch, i.left) = (0.2, (0.05..0.15).contains(&t)), |now, was, s| s.state == MoveState::Tether && s.hook.is_some() && now.left != was.left),
        ("the hook's swing", wear(G::AnchorHook, L::None, B::None, R::None, H::None), swing, |_, t, i| (i.pitch, i.right) = (0.2, (0.05..0.15).contains(&t)), |now, was, s| s.state == MoveState::Tether && now.right != was.right),
        ("an axe in a wall", wear(G::Adaptive, L::IceAxe, B::None, R::None, H::None), Vec3::new(125.0, 68.0, -299.6), |_, t, i| (i.yaw, i.pitch, i.left) = (-std::f32::consts::FRAC_PI_2 - 0.55, 0.4, (0.05..0.15).contains(&t)), |_, _, s| s.state == MoveState::AxeHang && s.hook.is_some()),
        ("a turn in midair", wear(G::Custom, L::Redirector, B::None, R::None, H::None), sky, |_, t, i| i.left = (0.3..0.4).contains(&t), |now, was, _| now.left != was.left),
        ("the sword", wear(G::Prime, L::None, B::Sword, R::None, H::None), Vec3::new(111.5, 45.05, -271.2), |_, t, i| (i.wish.y, i.back) = (1.0, (0.45..0.55).contains(&t)), |_, _, s| s.state == MoveState::Phase),
        ("the deck", wear(G::Aegis, L::None, B::Deck, R::None, H::None), deck, |_, t, i| (i.wish.y, i.back) = (1.0, (0.3..0.4).contains(&t)), |now, _, s| s.state == MoveState::Skate && now.gliding),
        ("the scope", wear(G::Bare, L::None, B::None, R::Scope, H::None), deck, |_, t, i| i.leg = (0.3..0.4).contains(&t), |now, _, _| now.scoped),
        ("the leg", wear(G::CyberArm, L::None, B::None, R::Radio, H::CyberLeg), deck, |_, t, i| i.hip = (0.3..0.4).contains(&t), |now, was, s| now.hip != was.hip && s.vel.y > 5.0),
        ("the can", wear(G::VaultHook, L::None, B::None, R::None, H::Can), deck, |_, t, i| i.hip = (0.3..0.4).contains(&t), |now, was, _| now.hip != was.hip),
        ("no limit", wear(G::Gilded, L::None, B::Uncapper, R::None, H::None), sky, |_, t, i| i.back = (0.2..0.3).contains(&t), |now, _, _| now.uncapped),
    ];
    for (name, worn, at, keys, seen) in acts {
        a.sim.loadout = worn;
        a.sim.teleport(at, east);
        a.warp += 1;
        (a.keys, a.script_t) = (None, 0.0);
        wait(3.0, "the new clothes", &mut [&mut a, &mut b], false, |p| p[1].last.get(&ada).is_some_and(|s| Outfit::unpack(s.outfit).loadout == worn && s.pos.distance(at) < 14.0));
        // Straight into it, from the same place every time.
        a.sim.teleport(at, east);
        a.sim.vel = if at == deck { Vec3::ZERO } else { Vec3::X * 6.0 };
        a.warp += 1;
        let was = live(&b);
        a.keys = Some(keys);
        wait(3.0, name, &mut [&mut a, &mut b], false, |p| p[1].last.get(&ada).is_some_and(|s| seen(live(p[1]), was, s)));
    }
    // Faster than anyone else may be, and still followed without a jump cut.
    let warp = b.last[&ada].warp;
    a.keys = None;
    a.sim.vel = Vec3::new(0.0, 60.0, -160.0);
    wait(2.0, "a very fast one", &mut [&mut a, &mut b], false, |p| p[1].last.get(&ada).is_some_and(|s| s.vel.length() > 140.0 && s.pos.z < -400.0));
    assert_eq!(b.last[&ada].warp, warp, "taken for a teleport");

    // A cable of one's own: there for others, and for whoever comes later.
    a.sim.loadout = wear(G::Runner, L::None, B::ZipPack, R::None, H::None);
    a.sim.teleport(deck, east);
    a.warp += 1;
    a.script_t = 0.0;
    // Plant one pole, run along the roof, plant the other.
    a.keys = Some(|_, t, i| {
        (i.pitch, i.wish.y) = (-0.36, if (0.5..1.5).contains(&t) { 1.0 } else { 0.0 });
        (i.back, i.left) = ((0.3..0.4).contains(&t), (2.2..2.3).contains(&t));
    });
    let lines = |p: &Peer| p.log.iter().rev().find_map(|e| if let NetEvent::Lines { owner, at } = e { (*owner == ada).then(|| at.clone()) } else { None }).unwrap_or_default();
    wait(4.0, "a cable", &mut [&mut a, &mut b], false, |p| lines(p[1]).len() == 1);
    assert_eq!(lines(&b)[0], (a.sim.lines[0].a, a.sim.lines[0].b));
    let mut c = Peer::join(&host, "Cy", 0, Weather::default());
    wait(4.0, "the cable that is already there", &mut [&mut a, &mut b, &mut c], false, |p| lines(p[2]).len() == 1);
    // And it carries other people too.
    c.sim.other_lines = lines(&c).into_iter().map(|(a, b)| shared::world::Zipline { a, b }).collect();
    let z = c.sim.other_lines[0];
    c.sim.teleport(z.a.lerp(z.b, 0.2) - Vec3::Y * 2.3, east);
    c.warp += 1;
    wait(3.0, "Cy on the cable", &mut [&mut a, &mut b, &mut c], false, |p| p[2].sim.state == MoveState::Zipline);

    // A door one of them runs through is open for all.
    let doors = &city().0.features.doors;
    let (index, d) = doors.iter().enumerate().find(|(_, d)| d.normal.x > 0.5).unwrap();
    a.sim.teleport(d.pos - Vec3::X * 2.5 + Vec3::Y * 0.05, east);
    a.sim.vel = Vec3::X * 9.0;
    a.warp += 1;
    a.keys = Some(|_, _, i| i.wish.y = 1.0);
    wait(3.0, "the door", &mut [&mut a, &mut b, &mut c], false, |p| p[1..].iter().all(|p| p.heard(|e| matches!(e, NetEvent::Door { index: i, act: DoorAct::Smash, .. } if *i == index))));
    assert!(!a.log.iter().any(|e| matches!(e, NetEvent::Door { .. })), "one's own door is no news");
    assert!(host.shutdown(), "server thread panicked");
}

/// Doors are open or shut for everybody at once, and what is behind them is there for all:
/// opened by one, gone through by the other, shut again; pressed by both in the same moment;
/// and as they are for somebody who comes later.
#[test]
fn doors_and_the_rooms_behind_them_are_the_same_for_all() {
    let host = host();
    let bad = Weather { delay: Duration::from_millis(35), jitter: Duration::from_millis(12), loss: 0.03 };
    let (mut a, mut b) = (Peer::join(&host, "Ada", 0, Weather::default()), Peer::join(&host, "Bo", 0, bad));
    let (c, _) = city();
    for p in [&mut a, &mut b] {
        p.world = Some(std::sync::Arc::new(c.world()));
    }
    let open = |p: &Peer, i: usize| p.world.as_ref().unwrap().door_open(i);
    wait(5.0, "join", &mut [&mut a, &mut b], false, |p| p.iter().all(|p| p.net.players.len() == 2));
    let house = c.interiors.iter().find(|i| c.features.doors[i.entries[0]].kind == DoorKind::Slide).expect("a lobby with glass doors");
    let (door, d) = (house.entries[0], c.features.doors[house.entries[0]]);
    // Which way is in.
    let mid = (house.min + house.max) * 0.5;
    let inward = d.normal * (mid - d.pos).dot(d.normal).signum();
    let press: Move = |_, t, i| i.interact = (0.2..0.3).contains(&t);
    let stand = |p: &mut Peer, at: Vec3, look: Vec3| {
        p.sim.teleport(at + Vec3::Y * 0.05, yaw_of(look));
        p.warp += 1;
        (p.keys, p.script_t) = (None, 0.0);
    };
    let settle = |t: f32, a: &mut Peer, b: &mut Peer| {
        let since = Instant::now();
        wait(t + 1.0, "a moment", &mut [a, b], false, |_| since.elapsed().as_secs_f32() > t);
    };
    stand(&mut a, d.pos - inward * 1.6, inward);
    stand(&mut b, d.pos - inward * 3.0, inward);
    settle(0.4, &mut a, &mut b);
    assert!(!open(&a, door) && !open(&b, door));
    a.keys = Some(press);
    wait(3.0, "Bo to see the door open", &mut [&mut a, &mut b], false, |p| open(p[1], door));
    // Bo walks in, slowly, so it is not Bo's own running that opens anything.
    stand(&mut a, d.pos - inward * 2.0 + inward.cross(Vec3::Y) * 1.2, inward);
    b.keys = Some(|_, _, i| (i.wish.y, i.walk) = (1.0, true));
    let bo = b.net.id;
    let inside = |v: Vec3| v.cmpge(house.min).all() && v.cmple(house.max).all() && (v - d.pos).dot(inward) > 1.0;
    wait(5.0, "Ada to see Bo in the lobby", &mut [&mut a, &mut b], false, |p| p[0].last.get(&bo).is_some_and(|s| inside(s.pos)));
    assert!(!b.heard(|e| matches!(e, NetEvent::Door { act: DoorAct::Shut, .. })));
    // And shuts it from in there.
    stand(&mut b, d.pos + inward * 1.5, -inward);
    settle(0.3, &mut a, &mut b);
    b.keys = Some(press);
    wait(3.0, "Ada to see it shut", &mut [&mut a, &mut b], false, |p| !open(p[0], door));
    // Both at once, five times over: whatever comes of it, it is the same for both.
    for round in 0..5 {
        for p in [&mut a, &mut b] {
            (p.keys, p.script_t) = (Some(press), 0.0);
        }
        settle(0.75, &mut a, &mut b);
        assert_eq!(open(&a, door), open(&b, door), "after round {round}");
    }
    // Hammering it is refused at some point, and even then they agree.
    for k in 0..40 {
        let act = if k % 2 == 0 { DoorAct::Open } else { DoorAct::Shut };
        a.world.as_ref().unwrap().set_door(door, act == DoorAct::Open);
        a.net.door(door, act);
    }
    settle(0.9, &mut a, &mut b);
    assert_eq!(open(&a, door), open(&b, door), "after a flood");
    // Leave it open for whoever comes, and a steel one off its hinges.
    settle(1.5, &mut a, &mut b);
    if !open(&a, door) {
        (a.keys, a.script_t) = (Some(press), 0.0);
        wait(3.0, "it to open once more", &mut [&mut a, &mut b], false, |p| open(p[0], door) && open(p[1], door));
    }
    let (steel, s) = c.features.doors.iter().enumerate().find(|(_, d)| d.kind == DoorKind::Red).unwrap();
    stand(&mut a, s.pos - s.normal * 2.5, s.normal);
    a.sim.vel = s.normal * 9.0;
    a.keys = Some(|_, _, i| i.wish.y = 1.0);
    wait(3.0, "the steel door", &mut [&mut a, &mut b], false, |p| open(p[1], steel));
    settle(0.6, &mut a, &mut b);
    let mut late = Peer::join(&host, "Cy", 0, bad);
    late.world = Some(std::sync::Arc::new(c.world()));
    wait(5.0, "Cy to know both doors", &mut [&mut a, &mut b, &mut late], false, |p| open(p[2], door) && open(p[2], steel));
    let ago = |i: usize| late.log.iter().find_map(|e| if let NetEvent::Door { index, act, ago } = e { (*index == i).then_some((*act, *ago)) } else { None }).unwrap();
    assert_eq!(ago(door).0, DoorAct::Open);
    assert!(ago(steel).0 == DoorAct::Smash && (0.5..4.0).contains(&ago(steel).1), "{:?}", ago(steel));
    // Nobody opens a door on the other side of town, and nobody opens a pane at all.
    let far = c.features.doors.iter().position(|f| f.kind == DoorKind::Red && f.pos.distance(a.sim.pos) > 300.0).unwrap();
    let pane = house.panes[0];
    for i in [far, pane] {
        a.world.as_ref().unwrap().set_door(i, true);
        a.net.door(i, DoorAct::Open);
    }
    wait(3.0, "the truth about those", &mut [&mut a, &mut b, &mut late], false, |p| !open(p[0], far) && !open(p[0], pane));
    assert!(!open(&b, far) && !open(&b, pane));
    assert!(host.shutdown(), "server thread panicked");
}

/// Clock, sky and cars are the same for all, however bad the line; and one of them looks
/// after the sky.
#[test]
fn everybody_shares_one_sky_and_the_same_cars() {
    use shared::climate::{Choice, Climate, Weather as Sky};
    let sky = Choice { hour: 18.0, cycle: Some(10.0), weather: Sky::Rain };
    let host = Hosted::start("127.0.0.1:0", Config { quiet: true, sky, clock: 500.0, ..Default::default() }).unwrap();
    let bad = Weather { delay: Duration::from_millis(45), jitter: Duration::from_millis(12), loss: 0.03 };
    let mut a = Peer::join(&host, "Ada", 0, Weather::default());
    let mut b = Peer::join(&host, "Bo", 0, bad);
    let heard = |p: &Peer| p.log.iter().rev().find_map(|e| if let NetEvent::Climate(c) = e { Some(*c) } else { None });
    wait(6.0, "both hear of the sky", &mut [&mut a, &mut b], false, |p| p.iter().all(|p| heard(p).is_some() && p.net.players.len() == 2));
    assert_eq!(heard(&a).unwrap().now, sky);
    // A second for the clocks to settle.
    let t = Instant::now();
    wait(4.0, "clocks", &mut [&mut a, &mut b], false, |_| t.elapsed().as_secs_f32() > 1.6);
    let traffic = shared::traffic::Traffic::new(shared::DEFAULT_SEED);
    let mut worst = 0f32;
    let t = Instant::now();
    wait(4.0, "a while", &mut [&mut a, &mut b], false, |p| {
        let (x, y) = (p[0].net.world_clock(), p[1].net.world_clock());
        assert!((500.0..520.0).contains(&x) && (x - y).abs() < 0.035, "clocks {x} and {y}");
        for car in (0..traffic.cars.len()).step_by(7) {
            let (p, q) = (traffic.pose(car, x), traffic.pose(car, y));
            let off = p.pos.distance(q.pos);
            // But for those that are just leaving the city at one end and coming in at the other.
            worst = worst.max(if off > 500.0 { 0.0 } else { off });
        }
        t.elapsed().as_secs_f32() > 1.0
    });
    println!("the same car is at most {:.0} cm apart on two screens", worst * 100.0);
    assert!(worst < 0.5, "{worst} m");
    let agree = |a: &Peer, b: &Peer| {
        let of = |p: &Peer| -> (Climate, f64) { (heard(p).unwrap(), 512.0) };
        let ((x, t), (y, u)) = (of(a), of(b));
        (x.hour(t) - y.hour(u)).abs() < 1e-3 && x.air(shared::DEFAULT_SEED, t) == y.air(shared::DEFAULT_SEED, u)
    };
    assert!(agree(&a, &b));
    // The first one here changes it, for both.
    let snow = Choice { hour: 0.0, cycle: None, weather: Sky::Snow };
    a.net.climate(snow);
    wait(5.0, "snow for both", &mut [&mut a, &mut b], false, |p| p.iter().all(|p| heard(p).is_some_and(|c| c.now == snow)));
    assert!(agree(&a, &b));
    // The second is told that it is not theirs to change.
    b.net.climate(sky);
    wait(5.0, "a refusal", &mut [&mut a, &mut b], false, |p| p[1].log.iter().any(|e| matches!(e, NetEvent::Notice(t) if t.contains("Ada"))));
    assert_eq!(heard(&a).unwrap().now, snow);
    // Until the first has gone.
    a.net.leave();
    b.net.climate(sky);
    let t = Instant::now();
    wait(6.0, "it is theirs now", &mut [&mut b], false, |p| {
        if t.elapsed().as_millis() % 400 < 3 {
            p[0].net.world_clock();
        }
        heard(p[0]).is_some_and(|c| c.now == sky)
    });
    assert!(host.shutdown());
}
