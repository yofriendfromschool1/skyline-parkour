//! How fast is fast: medals, and the runner that sets the times for them.
//!
//! Nobody wrote the times down. The same runner that proves a line can be done runs every
//! one of them once when a city is made, with nothing but plain technique, and medals go
//! by its time. That also makes it the opponent to run against.

use crate::bot::{Bot, Waypoint};
use crate::city::{City, Course, Kit};
use crate::missions::{Attempt, Happened, Mission, Outcome};
use crate::movement::{MoveInput, PlayerSim, Tuning, yaw_of};
use crate::trials::{GHOST_STEP, GhostSample, Record, Run, TrialEvent};
use crate::world::CollisionWorld;
use crate::SIM_DT;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Medal {
    Bronze,
    Silver,
    Gold,
    Master,
}

impl Medal {
    pub const ALL: [Medal; 4] = [Medal::Bronze, Medal::Silver, Medal::Gold, Medal::Master];

    pub fn name(self) -> &'static str {
        match self {
            Self::Bronze => "Bronze",
            Self::Silver => "Silver",
            Self::Gold => "Gold",
            Self::Master => "Master",
        }
    }

    /// Share of the runner's time that earns it.
    pub fn share(self) -> f32 {
        match self {
            Self::Bronze => 1.80,
            Self::Silver => 1.35,
            Self::Gold => 1.08,
            Self::Master => 0.90,
        }
    }

    /// The slowest time that earns it, where the runner takes `par` milliseconds.
    pub fn time(self, par: u32) -> u32 {
        (par as f32 * self.share()).round() as u32
    }

    /// What a time is worth.
    pub fn of(ms: u32, par: u32) -> Option<Medal> {
        Self::ALL.into_iter().rev().find(|m| ms > 0 && ms <= m.time(par))
    }
}

/// How long a mission may take at most: a little more than bronze.
pub fn limit(par: u32) -> f32 {
    (Medal::Bronze.time(par) as f32 / 1000.0 * 1.25).max(20.0)
}

/// Longest a leg may take; a long cable is most of twenty seconds.
const PATIENCE: f32 = 27.0;

/// A body at the start of a line, with whatever the line calls for, and its runner.
fn at_start(path: &[Waypoint], kit: Kit, world: &impl CollisionWorld, city: &City) -> (PlayerSim, Bot) {
    let start = path[0].pos;
    let mut p = PlayerSim::new(start + Vec3::Y * 0.05, yaw_of(path[1].pos - start));
    kit.wear(&mut p.loadout);
    for _ in 0..12 {
        p.step(&MoveInput { yaw: p.yaw, ..Default::default() }, world, &city.features, &Tuning::default(), SIM_DT);
    }
    p.events.clear();
    (p, Bot::new(path.to_vec(), start))
}

/// The runner's time on a course, with splits and every step of it.
pub fn of_course(c: &Course, world: &impl CollisionWorld, city: &City) -> Option<Record> {
    let (mut p, mut bot) = at_start(&c.path, c.kit, world, city);
    let mut run = Run::default();
    let mut out = Record::default();
    while !bot.done() && bot.leg_t < PATIENCE {
        let was = p.pos;
        let input = bot.think(&p, world, SIM_DT);
        p.step(&input, world, &city.features, &Tuning::default(), SIM_DT);
        p.events.clear();
        let event = run.update(&c.gates, was, p.pos, SIM_DT);
        if run.active() && out.ghost.last().is_none_or(|s| run.time - s.t >= GHOST_STEP) {
            out.ghost.push(GhostSample { t: run.time, pos: p.pos, yaw: p.yaw, state: p.state });
        }
        if let Some(TrialEvent::Finished(t)) = event {
            out.ms = (t * 1000.0).round() as u32;
            out.splits = run.splits.clone();
            return Some(out);
        }
    }
    None
}

/// The runner's time for a mission.
pub fn of_mission(m: &Mission, world: &impl CollisionWorld, city: &City) -> Option<u32> {
    let (mut p, mut bot) = at_start(&m.path, Kit::None, world, city);
    let mut go = Attempt::default();
    while !bot.done() && bot.leg_t < PATIENCE {
        let was = p.pos;
        let input = bot.think(&p, world, SIM_DT);
        p.step(&input, world, &city.features, &Tuning::default(), SIM_DT);
        let events = std::mem::take(&mut p.events);
        match go.update(m, f32::MAX, was, &p, &events, SIM_DT) {
            Some(Happened::Over(Outcome::Done(ms))) => return Some(ms),
            Some(Happened::Over(_)) => return None,
            _ => {}
        }
    }
    None
}

/// Every time there is to beat in a city.
#[derive(Clone, Debug, Default)]
pub struct Paces {
    pub courses: Vec<Option<Record>>,
    pub races: Vec<Option<Record>>,
    pub missions: Vec<Option<u32>>,
}

impl Paces {
    /// Run them all, on as many cores as there are.
    pub fn of(city: &City, world: &(impl CollisionWorld + Sync)) -> Self {
        enum Job<'a> {
            Course(&'a Course),
            Mission(&'a Mission),
        }
        enum Got {
            Course(Option<Record>),
            Mission(Option<u32>),
        }
        let jobs: Vec<Job> = city.courses.iter().chain(&city.races).map(Job::Course).chain(city.missions.iter().map(Job::Mission)).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        let mut done: Vec<(usize, Got)> = std::thread::scope(|s| {
            let hands: Vec<_> = (0..threads)
                .map(|_| {
                    s.spawn(|| {
                        let mut out = vec![];
                        loop {
                            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            out.push((i, match jobs.get(i) {
                                Some(Job::Course(c)) => Got::Course(of_course(c, world, city)),
                                Some(Job::Mission(m)) => Got::Mission(of_mission(m, world, city)),
                                None => break out,
                            }));
                        }
                    })
                })
                .collect();
            hands.into_iter().flat_map(|h| h.join().expect("a pace runner")).collect()
        });
        done.sort_by_key(|d| d.0);
        let mut out = Self::default();
        for (i, got) in done {
            match got {
                Got::Course(r) if i < city.courses.len() => out.courses.push(r),
                Got::Course(r) => out.races.push(r),
                Got::Mission(t) => out.missions.push(t),
            }
        }
        out
    }
}

/// A run stretched or squeezed to take another time.
pub fn at_pace(r: &Record, ms: u32) -> Record {
    let k = ms as f32 / r.ms.max(1) as f32;
    Record { ms, splits: r.splits.iter().map(|s| s * k).collect(), ghost: r.ghost.iter().map(|g| GhostSample { t: g.t * k, ..*g }).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn medals_go_by_the_runner() {
        assert_eq!(Medal::of(0, 60_000), None);
        assert_eq!(Medal::of(53_000, 60_000), Some(Medal::Master));
        assert_eq!(Medal::of(60_000, 60_000), Some(Medal::Gold));
        assert_eq!(Medal::of(80_000, 60_000), Some(Medal::Silver));
        assert_eq!(Medal::of(108_000, 60_000), Some(Medal::Bronze));
        assert_eq!(Medal::of(108_100, 60_000), None);
        assert!(limit(60_000) > 108.0);
    }

    #[test]
    fn everything_there_is_can_be_done() {
        let city = City::generate(crate::DEFAULT_SEED);
        let world = city.world();
        let began = std::time::Instant::now();
        let p = Paces::of(&city, &world);
        println!("{} runs in {:.2?}", p.courses.len() + p.races.len() + p.missions.len(), began.elapsed());
        let mut bad = vec![];
        for (what, c, r) in city.courses.iter().zip(&p.courses).map(|(c, r)| ("trial", c, r)).chain(city.races.iter().zip(&p.races).map(|(c, r)| ("race", c, r))) {
            match r {
                Some(r) => println!("{what:<8} {:<26} {:<13} {:>6.1} s, {} rings, {} samples", c.name, c.level.name(), r.ms as f32 / 1000.0, c.gates.len(), r.ghost.len()),
                None => bad.push(format!("{what} {}", c.name)),
            }
            if let Some(r) = r {
                assert_eq!(r.splits.len() + 1, c.gates.len(), "{}", c.name);
            }
        }
        for (m, t) in city.missions.iter().zip(&p.missions) {
            match t {
                Some(t) => println!("mission  {:<26} {:<13} {:>6.1} s, {} tasks, {}", m.name, m.level.name(), *t as f32 / 1000.0, m.tasks.len(), m.kind.name()),
                None => bad.push(format!("mission {}", m.name)),
            }
        }
        assert!(bad.is_empty(), "cannot be done: {bad:?}");
        assert!(p.courses.len() >= 14 && p.races.len() == 6 && p.missions.len() >= 12);
        for k in crate::missions::Kind::ALL {
            assert!(city.missions.iter().filter(|m| m.kind == k).count() >= 3, "{}", k.name());
        }
    }
}
