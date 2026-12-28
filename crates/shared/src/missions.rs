//! Jobs in the city: what has to be done, by when, and what is not allowed. The client
//! runs them; nothing here knows about pictures or menus.

use crate::bot::Waypoint;
use crate::city::{District, Level};
use crate::movement::{MoveEvent, MoveState, PlayerSim};
use crate::trials::passed;
use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// Take something from one roof to others.
    Courier,
    /// Up, as high as it goes.
    Ascent,
    /// One combo that does not break.
    Flow,
    /// No gear, not a scratch, and never down in the street.
    Purist,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Courier, Kind::Ascent, Kind::Flow, Kind::Purist];

    pub fn name(self) -> &'static str {
        match self {
            Self::Courier => "Express Courier",
            Self::Ascent => "Vertical Ascent",
            Self::Flow => "Flow Master",
            Self::Purist => "Zero-Gear Purist",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Task {
    /// Be there; and what for.
    Reach(Vec3, &'static str),
    /// A combo of so many moves.
    Chain(u32),
    /// So many points in one combo.
    Score(u32),
}

impl Task {
    pub fn text(&self) -> String {
        match self {
            Task::Reach(_, what) => (*what).into(),
            Task::Chain(n) => format!("Combo of {n} moves"),
            Task::Score(n) => format!("{n} points in one combo"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    pub gearless: bool,
    /// Any lost health ends it.
    pub unhurt: bool,
    pub off_street: bool,
}

#[derive(Clone, Debug)]
pub struct Mission {
    pub name: &'static str,
    pub blurb: &'static str,
    pub kind: Kind,
    pub level: Level,
    pub district: District,
    pub start: Vec3,
    pub start_yaw: f32,
    pub tasks: Vec<Task>,
    pub rules: Rules,
    /// A line known to work.
    pub path: Vec<Waypoint>,
}

/// Down here it is the street.
pub const STREET: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Milliseconds.
    Done(u32),
    TimeUp,
    Fell,
    Hurt,
    Geared,
    Street,
}

impl Outcome {
    pub fn text(self) -> &'static str {
        match self {
            Self::Done(_) => "MISSION COMPLETE",
            Self::TimeUp => "OUT OF TIME",
            Self::Fell => "YOU WENT DOWN",
            Self::Hurt => "NOT A SCRATCH, REMEMBER?",
            Self::Geared => "NO GEAR ON THIS ONE",
            Self::Street => "KEEP OFF THE STREET",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Happened {
    /// Left the start: the clock runs.
    Begun,
    /// This task is done.
    Task(usize),
    Over(Outcome),
}

/// One go at a mission.
#[derive(Clone, Debug, Default)]
pub struct Attempt {
    pub task: usize,
    pub time: f32,
    pub running: bool,
    /// The best combo so far in the task at hand, as a share of what it asks for.
    pub share: f32,
    health: f32,
}

impl Attempt {
    /// One tick, in which the body went from `was` to where it is now. `limit` in seconds.
    pub fn update(&mut self, m: &Mission, limit: f32, was: Vec3, p: &PlayerSim, events: &[MoveEvent], dt: f32) -> Option<Happened> {
        if !self.running {
            self.health = p.health;
            if m.rules.gearless && !p.loadout.trial_legal() {
                return Some(Happened::Over(Outcome::Geared));
            }
            if p.pos.distance(m.start) > 2.5 {
                self.running = true;
                return Some(Happened::Begun);
            }
            return None;
        }
        self.time += dt;
        let over = |o| Some(Happened::Over(o));
        if p.state == MoveState::Dead || events.contains(&MoveEvent::Died) {
            return over(Outcome::Fell);
        }
        if m.rules.gearless && !p.loadout.trial_legal() {
            return over(Outcome::Geared);
        }
        if m.rules.unhurt && p.health < self.health - 0.5 {
            return over(Outcome::Hurt);
        }
        self.health = p.health;
        if m.rules.off_street && p.grounded && p.pos.y < STREET {
            return over(Outcome::Street);
        }
        if self.time >= limit {
            return over(Outcome::TimeUp);
        }
        let task = m.tasks.get(self.task)?;
        // A combo counts while it runs and when it is put away.
        let banked = events.iter().find_map(|e| if let MoveEvent::Banked { score, chain } = e { Some((*score, *chain)) } else { None });
        let (score, chain) = banked.unwrap_or((p.flow.score, p.flow.chain));
        self.share = match task {
            Task::Reach(at, _) => passed(was, p.pos, *at) as u8 as f32,
            Task::Chain(n) => chain.max(p.flow.chain) as f32 / *n as f32,
            Task::Score(n) => score.max(p.flow.score) / *n as f32,
        };
        if self.share < 1.0 {
            return None;
        }
        self.task += 1;
        self.share = 0.0;
        if self.task == m.tasks.len() {
            self.running = false;
            return over(Outcome::Done((self.time * 1000.0).round() as u32));
        }
        Some(Happened::Task(self.task - 1))
    }
}

/// XP for a mission done with this medal, 0 to 4.
pub fn mission_xp(level: Level, medal: u32) -> u32 {
    [150, 260, 420, 650][level as usize] * (4 + medal) / 4
}
