//! Wire format. Everything is `postcard`-encoded and fits one UDP datagram.
//!
//! Player state is sent unreliably every tick; joins, chat and results ride
//! along in the same packets through a small ack-based ordered channel.

use crate::GameMode;
use crate::climate::{Choice, Climate};
use crate::movement::{DoorAct, MoveState};
use glam::Vec3;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::VecDeque;

pub const PROTOCOL: u16 = 17;
/// Stay under common tunnel MTUs (Tailscale uses 1280).
pub const MAX_PACKET: usize = 1180;
pub const MAX_NAME: usize = 16;
pub const MAX_CHAT: usize = 160;
/// Spring pads one player can have out.
pub const MAX_SPRINGS: usize = 3;
/// Cables of the zipline pack one player can have out.
pub const MAX_LINES: usize = 3;

pub type PlayerId = u16;

/// What other players need to see of someone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerState {
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub state: MoveState,
    pub tier: u8,
    /// Bumped on every respawn or teleport, so nobody interpolates across one.
    pub warp: u8,
    /// Grappler anchor, to draw the cable.
    pub hook: Option<Vec3>,
    /// Gear, colours, level and active effects: a packed [`crate::loadout::Outfit`].
    pub outfit: u64,
}

/// Quantised [`PlayerState`]: 4 mm positions, about 25 bytes on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireState {
    pos: [i32; 3],
    vel: [i16; 3],
    yaw: u16,
    pitch: i8,
    state: MoveState,
    tier: u8,
    warp: u8,
    hook: Option<[i16; 3]>,
    outfit: u64,
}

const POS_Q: f32 = 256.0;
const VEL_Q: f32 = 64.0;
const HOOK_Q: f32 = 16.0;

impl From<PlayerState> for WireState {
    fn from(s: PlayerState) -> Self {
        let turn = s.yaw.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
        Self {
            pos: (s.pos * POS_Q).round().as_ivec3().to_array(),
            vel: (s.vel * VEL_Q).round().as_i16vec3().to_array(),
            yaw: (turn * 65536.0) as u32 as u16,
            pitch: (s.pitch / std::f32::consts::FRAC_PI_2 * 127.0) as i8,
            state: s.state,
            tier: s.tier,
            warp: s.warp,
            hook: s.hook.map(|h| (h * HOOK_Q).round().as_i16vec3().to_array()),
            outfit: s.outfit,
        }
    }
}

impl From<WireState> for PlayerState {
    fn from(w: WireState) -> Self {
        let v = |a: [i16; 3], q: f32| Vec3::new(a[0] as f32, a[1] as f32, a[2] as f32) / q;
        let yaw = w.yaw as f32 / 65536.0 * std::f32::consts::TAU;
        Self {
            pos: Vec3::new(w.pos[0] as f32, w.pos[1] as f32, w.pos[2] as f32) / POS_Q,
            vel: v(w.vel, VEL_Q),
            yaw: if yaw > std::f32::consts::PI { yaw - std::f32::consts::TAU } else { yaw },
            pitch: w.pitch as f32 / 127.0 * std::f32::consts::FRAC_PI_2,
            state: w.state,
            tier: w.tier,
            warp: w.warp,
            hook: w.hook.map(|h| v(h, HOOK_Q)),
            outfit: w.outfit,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ClientEvent {
    Chat(String),
    /// Finished a course. The server checks this against what it saw.
    Finish { course: u8, geared: bool, ms: u32 },
    Race(RaceAsk),
    /// Where the player's spring pads are now, all of them.
    Springs(Vec<Vec3>),
    /// The same for the cables of a zipline pack, end to end.
    Lines(Vec<(Vec3, Vec3)>),
    /// Opened a door, shut it, or went right through it.
    Door { index: u16, act: DoorAct },
    /// Another hour or another weather, for everybody.
    Climate(Choice),
    /// Tag, Hide & Seek, or Ranked match control / rank badge update.
    Mode(crate::modes::ModeAsk),
}

/// What somebody wants with a race.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RaceAsk {
    Join(u8),
    Ready(bool),
    /// Gear for everybody, or for nobody. Whoever came first decides.
    Geared(bool),
    Leave,
}

/// Times are on the clock of the world, in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// Waiting until everybody is ready.
    #[default]
    Open,
    /// Everybody is, and off they go at this time.
    Set { go: u32 },
    Running { go: u32 },
    /// The result, until this time.
    Over { until: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Racer {
    pub id: PlayerId,
    pub ready: bool,
    /// The ring that is next, and how long after GO the last one was passed.
    pub next: u8,
    pub ms: u32,
    pub done: bool,
    /// Given up, left behind, or somewhere they cannot have run to.
    pub out: bool,
}

/// One race as everybody sees it, whoever is first first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaceState {
    pub race: u8,
    pub phase: Phase,
    pub geared: bool,
    pub racers: Vec<Racer>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardEntry {
    pub name: String,
    pub ms: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ServerEvent {
    Joined { id: PlayerId, name: String, color: u8 },
    Left { id: PlayerId },
    Chat { from: PlayerId, text: String },
    Notice(String),
    /// Those with gear have a board of their own.
    Board { course: u8, geared: bool, top: Vec<BoardEntry> },
    Race(RaceState),
    Springs { owner: PlayerId, at: Vec<Vec3> },
    Lines { owner: PlayerId, at: Vec<(Vec3, Vec3)> },
    /// What somebody did with a door, `ago` milliseconds since. For whoever did it as well:
    /// the order these come in is the same for all, and the last one counts.
    Door { by: PlayerId, index: u16, act: DoorAct, ago: u16 },
    Climate(Climate),
    /// Live Tag, Hide & Seek, or Ranked match state broadcast.
    Mode(crate::modes::ModeSnapshot),
    /// Competitive rank tier badge update for a player.
    Rank { id: PlayerId, tier: u8 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ClientPacket {
    Hello { proto: u16, name: String },
    Play {
        token: u32,
        /// Sender clock in milliseconds; remote playback runs on this timeline.
        time: u32,
        state: Option<WireState>,
        ack: u32,
        events: Vec<(u32, ClientEvent)>,
    },
    Bye { token: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: PlayerId,
    pub time: u32,
    pub state: WireState,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ServerPacket {
    Welcome { id: PlayerId, token: u32, seed: u64, mode: GameMode, hz: u8, color: u8, clock: u32 },
    Reject(String),
    Snapshot {
        tick: u32,
        /// Milliseconds on the clock of the world: traffic, sky and weather go by it.
        clock: u32,
        /// Echo of the newest client clock seen, for round-trip measurement,
        /// and how long the server sat on it.
        echo: u32,
        held: u16,
        ack: u32,
        events: Vec<(u32, ServerEvent)>,
        players: Vec<Entry>,
    },
}

/// Two magic bytes keep stray traffic on the port from being parsed at all.
const MAGIC: [u8; 2] = [0x5B, 0xA7];

pub fn encode<T: Serialize>(msg: &T) -> Vec<u8> {
    let mut buf = MAGIC.to_vec();
    buf = postcard::to_extend(msg, buf).expect("messages are always serialisable");
    buf
}

pub fn decode<T: DeserializeOwned>(data: &[u8]) -> Option<T> {
    postcard::from_bytes(data.strip_prefix(&MAGIC)?).ok()
}

/// Ordered, reliable event stream carried inside unreliable packets. Unacked
/// events are simply repeated, which is cheap because they are rare and small.
#[derive(Debug)]
pub struct Reliable<Out, In> {
    out: VecDeque<(u32, Out)>,
    next_out: u32,
    next_in: u32,
    _in: std::marker::PhantomData<In>,
}

impl<Out, In> Default for Reliable<Out, In> {
    fn default() -> Self {
        Self { out: VecDeque::new(), next_out: 1, next_in: 1, _in: std::marker::PhantomData }
    }
}

impl<Out: Clone + Serialize, In> Reliable<Out, In> {
    pub fn push(&mut self, ev: Out) {
        self.out.push_back((self.next_out, ev));
        self.next_out += 1;
    }

    pub fn backlog(&self) -> usize {
        self.out.len()
    }

    /// Oldest unacknowledged events that fit in `budget` bytes.
    pub fn pending(&self, budget: usize) -> Vec<(u32, Out)> {
        let mut used = 0;
        let mut v = Vec::new();
        for e in &self.out {
            used += postcard::experimental::serialized_size(e).unwrap_or(budget);
            if used > budget && !v.is_empty() {
                break;
            }
            v.push(e.clone());
        }
        v
    }

    /// The other side has everything up to and including `ack`.
    pub fn acked(&mut self, ack: u32) {
        while self.out.front().is_some_and(|e| e.0 <= ack) {
            self.out.pop_front();
        }
    }

    pub fn ack(&self) -> u32 {
        self.next_in - 1
    }

    /// Keep events that are next in line, drop duplicates and gaps.
    pub fn accept(&mut self, events: Vec<(u32, In)>) -> Vec<In> {
        let mut got = Vec::new();
        for (seq, ev) in events {
            if seq == self.next_in {
                self.next_in += 1;
                got.push(ev);
            }
        }
        got
    }
}

/// Printable, trimmed and length-limited; used on every string from the network.
pub fn clean(text: &str, max: usize) -> String {
    let t: String = text.chars().filter(|c| !c.is_control()).take(max).collect();
    t.trim().to_string()
}

/// `mm:ss.mmm`
pub fn format_ms(ms: u32) -> String {
    format!("{:02}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PlayerState {
        PlayerState {
            pos: Vec3::new(-512.345, 187.12, 599.9),
            vel: Vec3::new(-14.2, 7.7, 0.03),
            yaw: -2.5,
            pitch: 0.7,
            state: MoveState::WallrunL,
            tier: 4,
            warp: 9,
            hook: Some(Vec3::new(100.0, 210.0, -300.0)),
            outfit: 0x3F_FFFF_FFFF,
        }
    }

    #[test]
    fn state_survives_quantisation() {
        let (a, b) = (sample(), PlayerState::from(WireState::from(sample())));
        assert!(a.pos.distance(b.pos) < 0.005);
        assert!(a.vel.distance(b.vel) < 0.03);
        assert!((a.yaw - b.yaw).abs() < 0.001 && (a.pitch - b.pitch).abs() < 0.02);
        assert_eq!((a.state, a.tier, a.warp, a.outfit), (b.state, b.tier, b.warp, b.outfit));
        assert!(a.hook.unwrap().distance(b.hook.unwrap()) < 0.1);
    }

    #[test]
    fn full_room_fits_in_few_packets() {
        let e = Entry { id: 31, time: 9_999_999, state: WireState::from(sample()) };
        let size = postcard::to_stdvec(&e).unwrap().len();
        println!("{size} bytes per player");
        assert!(size <= 44);
    }

    #[test]
    fn garbage_is_rejected_quietly() {
        assert!(decode::<ClientPacket>(b"").is_none());
        assert!(decode::<ClientPacket>(&[0x5B, 0xA7, 99, 1, 2, 3]).is_none());
        let mut rng = crate::rng::Rng::new(5);
        for _ in 0..20_000 {
            let mut d = MAGIC.to_vec();
            d.extend((0..rng.below(60)).map(|_| rng.next_u64() as u8));
            let _ = decode::<ClientPacket>(&d);
            let _ = decode::<ServerPacket>(&d);
        }
    }

    #[test]
    fn reliable_channel_survives_loss_and_duplication() {
        let mut a: Reliable<u32, u32> = Reliable::default();
        let mut b: Reliable<u32, u32> = Reliable::default();
        let mut rng = crate::rng::Rng::new(3);
        let mut got = Vec::new();
        for i in 0..600u32 {
            if i < 200 {
                a.push(i);
            }
            let packet = a.pending(64);
            if rng.chance(0.5) {
                got.extend(b.accept(packet.clone()));
                got.extend(b.accept(packet));
            }
            if rng.chance(0.5) {
                a.acked(b.ack());
            }
        }
        assert_eq!(got, (0..200).collect::<Vec<_>>());
        assert_eq!(a.backlog(), 0);
    }

    #[test]
    fn text_is_sanitised() {
        assert_eq!(clean("  hi\n\u{7}there  ", 20), "hithere");
        assert_eq!(clean("abcdef", 3), "abc");
        assert_eq!(format_ms(83_456), "01:23.456");
    }
}
