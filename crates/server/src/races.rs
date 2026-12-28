//! Races between players: a place for each at the start, everybody ready, three, two, one,
//! and then who passes which ring when, by one clock for all.

use shared::glam::Vec3;
use shared::protocol::{Phase, PlayerId, RaceState, Racer};
use shared::trials::passed;

/// From the last one being ready to GO, milliseconds.
const COUNTDOWN: u32 = 4_000;
/// How long the others have once somebody has won, and how long the result stays up.
const STRAGGLERS: u32 = 45_000;
const PODIUM: u32 = 12_000;

pub struct Race {
    pub gates: Vec<Vec3>,
    pub state: RaceState,
    won: Option<u32>,
}

impl Race {
    pub fn new(race: u8, gates: Vec<Vec3>) -> Self {
        Self { gates, state: RaceState { race, phase: Phase::Open, geared: false, racers: vec![] }, won: None }
    }

    fn of(&mut self, id: PlayerId) -> Option<&mut Racer> {
        self.state.racers.iter_mut().find(|r| r.id == id)
    }

    pub fn has(&self, id: PlayerId) -> bool {
        self.state.racers.iter().any(|r| r.id == id)
    }

    /// Whether somebody could take a place now.
    pub fn open(&self) -> bool {
        matches!(self.state.phase, Phase::Open | Phase::Set { .. }) && self.state.racers.len() < shared::city::GRID
    }

    pub fn join(&mut self, id: PlayerId) -> bool {
        if !self.open() || self.has(id) {
            return false;
        }
        self.state.racers.push(Racer { id, ready: false, next: 1, ms: 0, done: false, out: false });
        // Whoever comes in has to say they are ready, too.
        self.state.phase = Phase::Open;
        true
    }

    pub fn leave(&mut self, id: PlayerId) -> bool {
        let n = self.state.racers.len();
        self.state.racers.retain(|r| r.id != id);
        if self.state.racers.is_empty() {
            (self.state.phase, self.state.geared, self.won) = (Phase::Open, false, None);
        }
        n != self.state.racers.len()
    }

    pub fn ready(&mut self, id: PlayerId, ready: bool) -> bool {
        if !matches!(self.state.phase, Phase::Open | Phase::Set { .. }) {
            return false;
        }
        let Some(r) = self.of(id) else { return false };
        r.ready = ready;
        if !ready {
            self.state.phase = Phase::Open;
        }
        true
    }

    /// With gear or without: whoever came first says so, before it starts.
    pub fn geared(&mut self, id: PlayerId, geared: bool) -> bool {
        let first = self.state.racers.first().is_some_and(|r| r.id == id);
        if !first || self.state.phase != Phase::Open || self.state.geared == geared {
            return false;
        }
        self.state.geared = geared;
        // That is news for everybody who has agreed already.
        self.state.racers.iter_mut().for_each(|r| r.ready = false);
        true
    }

    /// Somebody has moved from `a` to `b`. `fair`: wears nothing this race does not allow.
    pub fn moved(&mut self, id: PlayerId, a: Vec3, b: Vec3, warped: bool, fair: bool, now: u32) -> bool {
        let Phase::Running { go } = self.state.phase else { return false };
        let gates = std::mem::take(&mut self.gates);
        let news = self.of(id).is_some_and(|r| {
            if r.done || r.out {
                return false;
            }
            if warped {
                // Back to the last ring is the price of a fall. Anywhere else is out.
                let last = gates[r.next as usize - 1];
                r.out = b.distance(last) > 6.0;
                return r.out;
            }
            if !fair || !passed(a, b, gates[r.next as usize]) {
                return false;
            }
            r.next += 1;
            r.ms = now.saturating_sub(go);
            r.done = r.next as usize == gates.len();
            true
        });
        self.gates = gates;
        if news {
            let (done, best) = (self.state.racers.iter().any(|r| r.done), self.won);
            if done && best.is_none() {
                self.won = Some(now);
            }
            self.rank();
        }
        news
    }

    /// The first of them first.
    fn rank(&mut self) {
        self.state.racers.sort_by_key(|r| (r.out, !r.done, if r.done { 0 } else { u8::MAX - r.next }, r.ms));
    }

    /// What time alone brings about.
    pub fn tick(&mut self, now: u32) -> bool {
        let racers = &mut self.state.racers;
        match self.state.phase {
            Phase::Open if !racers.is_empty() && racers.iter().all(|r| r.ready) => {
                racers.iter_mut().for_each(|r| (r.next, r.ms, r.done, r.out) = (1, 0, false, false));
                self.won = None;
                self.state.phase = Phase::Set { go: now + COUNTDOWN };
                true
            }
            Phase::Set { go } if now >= go => {
                self.state.phase = Phase::Running { go };
                true
            }
            Phase::Running { .. } => {
                let late = self.won.is_some_and(|w| now > w + STRAGGLERS);
                if !late && !racers.iter().all(|r| r.done || r.out) {
                    return false;
                }
                racers.iter_mut().filter(|r| !r.done).for_each(|r| r.out = true);
                self.rank();
                self.state.phase = Phase::Over { until: now + PODIUM };
                true
            }
            Phase::Over { until } if now >= until => {
                self.state.racers.iter_mut().for_each(|r| (r.ready, r.next, r.ms, r.done, r.out) = (false, 1, 0, false, false));
                self.state.phase = Phase::Open;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn race() -> Race {
        Race::new(3, (0..4).map(|k| Vec3::X * 20.0 * k as f32).collect())
    }

    /// Run somebody along x from one place to another.
    fn go(r: &mut Race, id: PlayerId, from: f32, to: f32, now: u32) {
        r.moved(id, Vec3::new(from, 0.6, 0.0), Vec3::new(to, 0.6, 0.0), false, true, now);
    }

    #[test]
    fn a_race_from_the_lobby_to_the_podium() {
        let mut r = race();
        assert!(r.join(1) && r.join(2) && !r.join(1));
        assert!(!r.tick(0), "nobody is ready");
        r.ready(1, true);
        assert!(!r.tick(100), "one is not");
        r.ready(2, true);
        assert!(r.tick(200));
        assert_eq!(r.state.phase, Phase::Set { go: 4200 });
        // Off too soon: rings do not count yet.
        go(&mut r, 2, 0.0, 25.0, 3000);
        assert_eq!(r.of(2).unwrap().next, 1);
        assert!(!r.tick(4100) && r.tick(4200));
        go(&mut r, 1, 0.0, 21.0, 6200);
        go(&mut r, 2, 0.0, 21.0, 6000);
        // Two was there first.
        assert_eq!(r.state.racers.iter().map(|r| (r.id, r.next, r.ms)).collect::<Vec<_>>(), [(2, 2, 1800), (1, 2, 2000)]);
        go(&mut r, 1, 21.0, 41.0, 8000);
        go(&mut r, 1, 41.0, 61.0, 10_000);
        assert!(r.state.racers[0].id == 1 && r.state.racers[0].done && r.state.racers[0].ms == 5800);
        assert!(!r.tick(20_000), "the other may still finish");
        assert!(r.tick(10_000 + STRAGGLERS + 1));
        assert!(matches!(r.state.phase, Phase::Over { .. }) && r.state.racers[1].out);
        // And then once more.
        assert!(r.tick(10_000 + STRAGGLERS + 1 + PODIUM));
        assert!(r.state.phase == Phase::Open && r.state.racers.iter().all(|r| !r.ready && r.next == 1));
    }

    #[test]
    fn whoever_flies_ahead_is_out_and_whoever_falls_is_not() {
        let mut r = race();
        r.join(1);
        r.ready(1, true);
        r.tick(0);
        r.tick(4000);
        go(&mut r, 1, 0.0, 21.0, 5000);
        r.moved(1, Vec3::X * 30.0, Vec3::X * 20.0, true, true, 6000);
        assert!(!r.state.racers[0].out, "back at the last ring");
        r.moved(1, Vec3::X * 20.0, Vec3::X * 59.0, true, true, 7000);
        assert!(r.state.racers[0].out);
        assert!(r.tick(7001), "nobody is left to wait for");
    }

    #[test]
    fn gear_is_agreed_on_before_and_a_change_is_asked_about() {
        let mut r = race();
        r.join(1);
        r.join(2);
        r.ready(2, true);
        assert!(!r.geared(2, true), "not theirs to say");
        assert!(r.geared(1, true) && !r.of(2).unwrap().ready);
        // Without leave, rings do not count for somebody who wears it.
        let mut r = race();
        r.join(1);
        r.ready(1, true);
        r.tick(0);
        r.tick(4000);
        assert!(!r.moved(1, Vec3::ZERO, Vec3::new(21.0, 0.6, 0.0), false, false, 5000));
        // The last to leave turns off the light.
        r.leave(1);
        assert_eq!(r.state, race().state);
    }

    #[test]
    fn nobody_drops_into_a_running_race() {
        let mut r = race();
        r.join(1);
        r.ready(1, true);
        r.tick(0);
        // Joining a countdown stops it.
        assert!(r.join(2) && r.state.phase == Phase::Open);
        r.ready(2, true);
        r.tick(10);
        r.tick(5000);
        assert!(!r.join(3) && !r.ready(1, false));
    }
}
